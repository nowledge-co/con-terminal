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
                   elsif path.start_with?('betaBuildLocalizations/')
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
    body = response.body.to_s.empty? ? {} : JSON.parse(response.body)
    unless response.is_a?(Net::HTTPSuccess)
      details = body.fetch('errors', []).map { |error| error['detail'] }.compact.join(', ')
      raise RequestError.new(response.code.to_i, "App Store Connect #{request.method} #{url.path} failed (#{response.code}): #{details}")
    end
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

def add_build_to_group(api, group_id, relationship)
  build_id = relationship.fetch(:data).fetch(:id)
  attempts = 0
  begin
    attempts += 1
    api.request("betaGroups/#{group_id}/relationships/builds", data: [relationship.fetch(:data)])
  rescue AppStoreConnect::RequestError => error
    # A freshly VALID build can be visible to reads before group assignment accepts it.
    raise unless attempts < 7 && error.status == 404 &&
                 error.message.include?("There is no resource of type 'builds' with id '#{build_id}'")

    warn "TestFlight build is not yet available to Public Beta. Retrying in 20 seconds (#{attempts}/6)."
    sleep 20
    retry
  end
end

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

deadline = Process.clock_gettime(Process::CLOCK_MONOTONIC) + 20 * 60
build = loop do
  candidate = api.request("builds?#{query}").first
  state = candidate&.dig('attributes', 'processingState')
  break candidate if state == 'VALID'
  abort "TestFlight build #{version} (#{number}) processing failed: #{state}" if %w[FAILED INVALID].include?(state)
  abort "Timed out waiting for TestFlight build #{version} (#{number}) to process" if Process.clock_gettime(Process::CLOCK_MONOTONIC) >= deadline
  puts "Waiting for Apple to process #{version} (#{number})"
  sleep 20
end

build_id = build.fetch('id')
abort "TestFlight build #{version} (#{number}) has expired" if build.dig('attributes', 'expired')
relationship = { data: { type: 'builds', id: build_id } }
localizations = api.request("builds/#{build_id}/betaBuildLocalizations")
unless localizations.any? { |locale| !locale.dig('attributes', 'whatsNew').to_s.strip.empty? }
  notes = 'Pair this build with con on your desktop. Try opening a live terminal and sending input from your phone.'
  english = localizations.find { |locale| locale.dig('attributes', 'locale') == 'en-US' }
  attributes = { whatsNew: notes }
  if english
    api.request("betaBuildLocalizations/#{english.fetch('id')}", data: {
      type: 'betaBuildLocalizations', id: english.fetch('id'), attributes: attributes
    })
  else
    api.request('betaBuildLocalizations', data: {
      type: 'betaBuildLocalizations', attributes: attributes.merge(locale: 'en-US'),
      relationships: { build: relationship }
    })
  end
end

path = "betaGroups/#{group.fetch('id')}/builds"
member = false
while path
  next_path = nil
  members = api.request(path) do |next_page|
    if next_page
      url = URI(next_page)
      abort 'Unexpected App Store Connect pagination URL' unless url.host == 'api.appstoreconnect.apple.com' && url.path.start_with?('/v1/')
      next_path = url.request_uri.delete_prefix('/v1/')
    end
  end
  member = members.any? { |existing| existing['id'] == build_id }
  break if member
  path = next_path
end
add_build_to_group(api, group.fetch('id'), relationship) unless member

detail_path = "builds/#{build_id}/buildBetaDetail"
state = api.request(detail_path).dig('attributes', 'externalBuildState')
if state == 'READY_FOR_BETA_SUBMISSION'
  api.request('betaAppReviewSubmissions', data: {
    type: 'betaAppReviewSubmissions', relationships: { build: relationship }
  })
  puts "TestFlight #{version} (#{number}) added to Public Beta and submitted for Apple review."
elsif %w[WAITING_FOR_BETA_REVIEW IN_BETA_REVIEW BETA_APPROVED IN_BETA_TESTING].include?(state)
  puts "TestFlight #{version} (#{number}) is in Public Beta. Apple external state: #{state}"
else
  abort "TestFlight #{version} (#{number}) cannot be distributed. Apple external state: #{state.inspect}"
end
