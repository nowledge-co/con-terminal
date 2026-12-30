require_relative 'distribute-testflight'

class Fixture
  attr_accessor :failures, :assignment_error, :lose_assignment_response, :lose_review_response
  attr_reader :time, :assignments, :submissions, :auto_notify

  def initialize
    @failures = 0
    @time = @assignments = @submissions = 0
  end

  def run
    PublicBetaDistribution.new(self, 'public', 'query', clock: -> { @time },
                               pause: ->(seconds) { @time += seconds }).run
  end

  def request(path, payload = nil)
    build = { 'id' => '226' }
    case path
    when 'builds?query'
      [build.merge('attributes' => { 'processingState' => 'VALID' })]
    when 'builds/226/betaBuildLocalizations'
      [{ 'attributes' => { 'whatsNew' => 'Try the terminal' } }]
    when 'betaGroups/public/builds'
      @member ? [build] : []
    when 'betaGroups/public/relationships/builds'
      raise 'Group assignment happened before enabling notifications' unless @auto_notify

      @assignments += 1
      raise @assignment_error if @assignment_error
      if @assignments <= @failures
        raise AppStoreConnect::RequestError.new(404, "There is no resource of type 'builds' with id '226'")
      end
      raise 'Wrong build assigned' unless payload == { data: [{ type: 'builds', id: '226' }] }

      @member = true
      raise Net::ReadTimeout if @lose_assignment_response
    when 'builds/226/buildBetaDetail'
      { 'id' => 'detail', 'attributes' => {
        'autoNotifyEnabled' => @auto_notify,
        'externalBuildState' => @submitted ? 'WAITING_FOR_BETA_REVIEW' : 'READY_FOR_BETA_SUBMISSION'
      } }
    when 'buildBetaDetails/detail'
      raise 'Incorrect build notification update' unless payload == {
        data: { type: 'buildBetaDetails', id: 'detail', attributes: { autoNotifyEnabled: true } }
      }

      @auto_notify = true
    when 'betaAppReviewSubmissions'
      @submissions += 1
      raise 'Review submitted before assignment' unless @member

      @submitted = true
      raise Net::ReadTimeout if @lose_review_response
    else
      raise "Unexpected request: #{path}"
    end
  end
end

delayed = Fixture.new
delayed.failures = 8
delayed.run
raise 'Apple propagation exceeded the old retry window' unless delayed.time > 120 && delayed.assignments == 9 && delayed.submissions == 1

ambiguous = Fixture.new
ambiguous.lose_assignment_response = ambiguous.lose_review_response = true
2.times { ambiguous.run }
raise 'Repeated a write that Apple had already accepted' unless ambiguous.assignments == 1 && ambiguous.submissions == 1

denied = Fixture.new
denied.assignment_error = AppStoreConnect::RequestError.new(403, 'Permission denied')
begin
  denied.run
  raise 'Expected a permanent error'
rescue AppStoreConnect::RequestError => error
  raise unless error.status == 403 && denied.time.zero? && denied.submissions.zero?
end

missing_group = Fixture.new
missing_group.assignment_error = AppStoreConnect::RequestError.new(404, "There is no resource of type 'betaGroups'")
begin
  missing_group.run
  raise 'Expected a missing-group error'
rescue AppStoreConnect::RequestError => error
  raise unless error.status == 404 && missing_group.time.zero?
end

fixture = Fixture.new
distribution = PublicBetaDistribution.new(fixture, 'public', 'query')
raise 'Unassigned build reported live' if distribution.available? || fixture.assignments.positive?
fixture.run
raise 'Waiting for Apple is not live' if distribution.available?
def fixture.request(path, payload = nil)
  raise 'Read-only status attempted a write' if payload
  return { 'attributes' => { 'externalBuildState' => 'IN_BETA_TESTING' } } if path.end_with?('/buildBetaDetail')

  super
end
raise 'Live public build not detected' unless distribution.available?

puts 'Public Beta reconciliation checks passed'
