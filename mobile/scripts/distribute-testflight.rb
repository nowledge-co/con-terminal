#!/usr/bin/env ruby
require 'base64'
require 'json'
require 'net/http'
require 'openssl'
require 'uri'

class AppStoreConnect
  class RequestError < StandardError
    attr_reader :status

    def initialize(status, message)
      @status = status
      super(message)
    end
  end

  def initialize
    @key = OpenSSL::PKey.read(Base64.decode64(ENV.fetch('ASC_API_KEY_BASE64')))
    @key_id = ENV.fetch('ASC_KEY_ID')
    @issuer = ENV.fetch('ASC_ISSUER_ID')
  end

  def request(path, payload = nil, &page)
    url = URI("https://api.appstoreconnect.apple.com/v1/#{path}")
    request_type = if !payload
                     Net::HTTP::Get
                   elsif path.start_with?('betaBuildLocalizations/', 'buildBetaDetails/')
                     Net::HTTP::Patch
                   else
                     Net::HTTP::Post
                   end
    request = request_type.new(url)
    request['Authorization'] = "Bearer #{token}"
    if payload
      request['Content-Type'] = 'application/json'
      request.body = JSON.generate(payload)
    end

    response = Net::HTTP.start(url.host, url.port, use_ssl: true, open_timeout: 15, read_timeout: 30) do |http|
      http.request(request)
    end
    unless response.is_a?(Net::HTTPSuccess)
      body = begin
        JSON.parse(response.body.to_s)
      rescue JSON::ParserError
        {}
      end
      details = body.fetch('errors', []).map { |error| error['detail'] }.compact.join(', ')
      raise RequestError.new(response.code.to_i, "App Store Connect #{request.method} #{url.path} failed (#{response.code}): #{details}")
    end
    body = response.body.to_s.empty? ? {} : JSON.parse(response.body)
    page&.call(body.dig('links', 'next'))
    body['data']
  end

  private

  def token
    header = { alg: 'ES256', kid: @key_id, typ: 'JWT' }
    claims = { iss: @issuer, exp: Time.now.to_i + 300, aud: 'appstoreconnect-v1' }
    message = [header, claims].map { |part| Base64.urlsafe_encode64(JSON.generate(part), padding: false) }.join('.')
    signature = OpenSSL::ASN1.decode(@key.sign('SHA256', message)).value.map do |part|
      part.value.to_s(2).rjust(32, "\0")
    end.join
    "#{message}.#{Base64.urlsafe_encode64(signature, padding: false)}"
  end
end

class PublicBetaDistribution
  SUBMITTED = %w[WAITING_FOR_BETA_REVIEW IN_BETA_REVIEW BETA_APPROVED IN_BETA_TESTING].freeze
  BUDGET = 110 * 60

  def initialize(api, group_id, build_query, clock: -> { Process.clock_gettime(Process::CLOCK_MONOTONIC) },
                 pause: ->(seconds) { sleep seconds })
    @api = api
    @group_id = group_id
    @build_query = build_query
    @clock = clock
    @pause = pause
  end

  # Upload success or review submission alone does not establish availability.
  def available?
    build = @api.request("builds?#{@build_query}").first
    return false unless build&.dig('attributes', 'processingState') == 'VALID'
    return false if build.dig('attributes', 'expired')

    id = build.fetch('id')
    member?(id) && external_state(id) == 'IN_BETA_TESTING'
  end

  def run
    deadline = @clock.call + BUDGET
    interval = 15
    loop do
      pending = advance
      return if pending.nil?

      remaining = deadline - @clock.call
      raise "Timed out distributing to Public Beta: #{pending}" unless remaining.positive?

      delay = [interval, remaining].min
      puts "Public Beta: #{pending}. Retrying in #{delay.ceil}s."
      @pause.call(delay)
      interval = [interval * 2, 120].min
    end
  end

  private

  def advance
    build = @api.request("builds?#{@build_query}").first
    state = build&.dig('attributes', 'processingState')
    raise "Build processing failed: #{state}" if %w[FAILED INVALID].include?(state)
    return "waiting for processing (#{state || 'upload not visible'})" unless state == 'VALID'
    raise 'Build has expired' if build.dig('attributes', 'expired')

    build_id = build.fetch('id')
    relationship = { data: { type: 'builds', id: build_id } }
    ensure_notes(build_id, relationship) unless @notes_written
    ensure_auto_notify(build_id) unless @auto_notify_enabled
    unless @assigned
      unless member?(build_id)
        @api.request("betaGroups/#{@group_id}/relationships/builds", data: [relationship.fetch(:data)])
      end
      @assigned = true
    end

    state = external_state(build_id)
    if SUBMITTED.include?(state)
      puts "Build #{build_id} is in Public Beta. Apple external state: #{state}."
    elsif state == 'READY_FOR_BETA_SUBMISSION'
      submit(build_id, relationship)
      puts "Build #{build_id} is in Public Beta and submitted for Apple review."
    elsif state == 'PROCESSING' || state.nil?
      return "waiting for external testing state (#{state || 'not visible'})"
    else
      raise "Build cannot be distributed. Apple external state: #{state.inspect}"
    end
    nil
  rescue AppStoreConnect::RequestError => error
    # A specific build can be readable before the external distribution APIs see
    # it. A missing group, wrong credentials, or rejected build needs attention.
    propagating = build_id && error.status == 404 &&
      error.message.include?("There is no resource of type 'builds' with id '#{build_id}'")
    raise unless propagating || error.status == 429 || (500..599).cover?(error.status)

    error.message
  rescue Net::OpenTimeout, Net::ReadTimeout, EOFError, Errno::ECONNRESET => error
    "App Store Connect connection interrupted (#{error.class})"
  end

  def ensure_notes(build_id, relationship)
    localizations = @api.request("builds/#{build_id}/betaBuildLocalizations")
    unless localizations.any? { |locale| !locale.dig('attributes', 'whatsNew').to_s.strip.empty? }
      notes = 'Pair this build with con on your desktop. Try opening a live terminal and sending input from your phone.'
      english = localizations.find { |locale| locale.dig('attributes', 'locale') == 'en-US' }
      attributes = { whatsNew: notes }
      if english
        @api.request("betaBuildLocalizations/#{english.fetch('id')}", data: {
          type: 'betaBuildLocalizations', id: english.fetch('id'), attributes: attributes
        })
      else
        @api.request('betaBuildLocalizations', data: {
          type: 'betaBuildLocalizations', attributes: attributes.merge(locale: 'en-US'),
          relationships: { build: relationship }
        })
      end
    end
    @notes_written = true
  end

  def member?(build_id)
    path = "betaGroups/#{@group_id}/builds"
    while path
      next_path = nil
      members = @api.request(path) do |next_page|
        if next_page
          url = URI(next_page)
          unless url.scheme == 'https' && url.host == 'api.appstoreconnect.apple.com' && url.path.start_with?('/v1/')
            raise 'Unexpected App Store Connect pagination URL'
          end

          next_path = url.request_uri.delete_prefix('/v1/')
        end
      end
      return true if members.any? { |existing| existing['id'] == build_id }

      path = next_path
    end
    false
  end

  def ensure_auto_notify(build_id)
    detail = beta_detail(build_id)
    unless detail.dig('attributes', 'autoNotifyEnabled')
      id = detail.fetch('id')
      @api.request("buildBetaDetails/#{id}", data: {
        type: 'buildBetaDetails', id: id, attributes: { autoNotifyEnabled: true }
      })
    end
    @auto_notify_enabled = true
  end

  def beta_detail(build_id)
    @api.request("builds/#{build_id}/buildBetaDetail")
  end

  def external_state(build_id)
    beta_detail(build_id).dig('attributes', 'externalBuildState')
  end

  def submit(build_id, relationship)
    @api.request('betaAppReviewSubmissions', data: {
      type: 'betaAppReviewSubmissions', relationships: { build: relationship }
    })
  rescue AppStoreConnect::RequestError => error
    # An accepted submission may race with a retry or a manual submission.
    raise unless error.status == 409 && SUBMITTED.include?(external_state(build_id))
  end
end

if $PROGRAM_NAME == __FILE__
  abort 'Expected --probe, --available or no arguments' unless [[], ['--probe'], ['--available']].include?(ARGV)
  api = AppStoreConnect.new
  version = ENV.fetch('MOBILE_VERSION')
  number = ENV.fetch('BUILD_NUMBER')
  bundle = 'co.nowledge.terminal.mobile'
  app = api.request("apps?filter%5BbundleId%5D=#{bundle}").first
  abort "App Store Connect app missing for #{bundle}" unless app
  app_id = app.fetch('id')
  query = URI.encode_www_form('filter[app]' => app_id, 'filter[version]' => number,
                              'filter[preReleaseVersion.version]' => version)
  if ARGV == ['--probe']
    candidate = api.request("builds?#{query}").first
    exit(candidate ? 0 : 10)
  end

  group = api.request("apps/#{app_id}/betaGroups").find do |candidate|
    attrs = candidate.fetch('attributes')
    attrs['name'] == 'Public Beta' && !attrs['isInternalGroup'] && attrs['publicLinkEnabled']
  end
  abort 'Public Beta group with an enabled public link is missing' unless group

  distribution = PublicBetaDistribution.new(api, group.fetch('id'), query)
  if ARGV == ['--available']
    abort "TestFlight #{version} (#{number}) is not available to Public Beta" unless distribution.available?
    puts "TestFlight #{version} (#{number}) is available to Public Beta."
    exit 0
  end

  puts "Reconciling TestFlight #{version} (#{number}) with Public Beta."
  distribution.run
end
