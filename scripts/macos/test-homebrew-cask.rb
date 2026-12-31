# frozen_string_literal: true

# Run with `brew ruby scripts/macos/test-homebrew-cask.rb`.
# Load the actual release template without tapping, downloading or installing.
require "yaml"
require "cask/cask_loader"
require "simulate_system"
require "open3"
require "livecheck/strategy"
require "livecheck/strategy/sparkle"

workflow_path = File.expand_path("../../.github/workflows/release-finalize.yml", __dir__)
workflow = YAML.load_file(workflow_path)
steps = workflow.fetch("jobs").values.flat_map { |job| job.fetch("steps", []) }
step = steps.find { |entry| entry["name"] == "Update cask formula" }
raise "Homebrew generation step not found" unless step

require "tmpdir"
require "digest"

def publish(step, tap, version, missing: false)
  channel = version.include?("-beta.") ? "beta" : "stable"
  prefix = channel == "beta" ? "con-Beta" : "con"
  script = step.fetch("run")
               .sub('${{ steps.meta.outputs.version }}', version)
               .sub('${{ steps.meta.outputs.channel }}', channel)
               .sub('https://x-access-token:${GH_TOKEN}@github.com/nowledge-co/homebrew-tap.git', tap)
  raise "Unisolated tap" if script.include?("github.com/nowledge-co/homebrew-tap")
  Dir.mktmpdir do |work|
    Dir.mkdir("#{work}/release-artifacts")
    %w[arm64 x86_64].each do |arch|
      name = missing && arch == "x86_64" ? "unrelated" : "#{prefix}-#{version}"
      File.write("#{work}/release-artifacts/#{name}-macos-#{arch}.dmg", arch)
    end
    output, status = Open3.capture2e({ "GH_TOKEN" => "fixture", "GIT_ALLOW_PROTOCOL" => "file" },
                                     "bash", "-c", script, chdir: work)
    if missing
      raise "Accepted wrong Intel DMG" if status.success? || !output.include?("Missing or empty")
    elsif !status.success?
      raise output
    end
  end
end

def git(*args)
  result, status = Open3.capture2e("git", *args)
  raise result unless status.success?

  result
end

# Exercise the exact shell step, including the first Stable publication in a
# Beta-only tap. Local transport is the only protocol available to the step.
casks = Dir.mktmpdir do |root|
  tap = "#{root}/tap.git"
  git("init", "-q", "-b", "main", root)
  File.write("#{root}/README.md", "fixture")
  Dir.mkdir("#{root}/Casks")
  File.write("#{root}/Casks/con-beta.rb", "  version \"0.1.0-beta.141\"\n")
  git("-C", root, "add", ".")
  git("-C", root, "-c", "user.name=test", "-c", "user.email=test@example.org", "commit", "-qm", "seed")
  git("clone", "--bare", root, tap)
  publish(step, tap, "0.1.0-beta.142")
  publish(step, tap, "1.0.0")
  head = git("--git-dir", tap, "rev-parse", "main")
  publish(step, tap, "1.0.1", missing: true)
  publish(step, tap, "0.9.0")
  publish(step, tap, "0.1.0-beta.99")
  publish(step, tap, "1.0.0")
  raise "Unexpected tap update" unless git("--git-dir", tap, "rev-parse", "main") == head

  %w[con con-beta].to_h { |name| [name, git("--git-dir", tap, "show", "main:Casks/#{name}.rb")] }
end

[
  ["con-beta", "con Beta", "0.1.0-beta.142"],
  ["con", "con", "1.0.0"],
].each do |token, app_name, version|
  channel = token == "con" ? "stable" : "beta"
  content = casks.fetch(token)
  raise "Shared config must survive channel changes" if content.include?("~/.config/con")
  raise "Unexpanded shell variable" if content.include?("${")
  raise "CLI artifact missing" unless content.include?('target: "con-cli"')

  { arm: "arm64", intel: "x86_64" }.each do |arch, suffix|
    # This evaluates cask metadata only; it does not build or execute binaries.
    Homebrew::SimulateSystem.with(arch: arch) do
      cask = Cask::CaskLoader::FromContentLoader.new(content).load(config: nil)
      raise "Wrong cask token" unless cask.token == token
      raise "Wrong cask version" unless cask.version.to_s == version
      raise "Cask must remain macOS-only" unless cask.depends_on.requires_macos?
      expected_url = "https://github.com/nowledge-co/con-terminal/releases/download/" \
                     "v#{version}/#{app_name.tr(" ", "-")}-#{version}-macos-#{suffix}.dmg"
      raise "Wrong architecture URL" unless cask.url.to_s == expected_url
      raise "Wrong architecture checksum" unless cask.sha256.to_s == Digest::SHA256.hexdigest(suffix)
      other = token == "con" ? "con-beta" : "con"
      raise "CLI ownership conflict missing" unless cask.conflicts_with.to_h.fetch(:cask) == [other]
      live = cask.livecheck
      raise "Wrong feed" unless live.url == "https://con-releases.nowledge.co/appcast/#{channel}-macos-#{suffix}.xml"
      raise "Expected Sparkle" unless live.strategy == :sparkle
      { version => [version], "1.2.3-rc.1" => [], "1.2.3-dev.4" => [],
        (channel == "beta" ? "1.2.3" : "1.2.3-beta.1") => [] }.each do |tag, expected|
        item = Homebrew::Livecheck::Strategy::Sparkle::Item.new(url: expected_url.gsub(version, tag))
        found = Array(live.strategy_block.call(item))
        raise "Unexpected livecheck result for #{tag}: #{found.inspect}" unless found == expected
      end
      puts "#{token} (#{suffix}): generated cask loads with matching URL and checksum"
    end
  end
end

# The optional DMG rehearsal consumes exactly the casks loaded above.
if ARGV.one?
  casks.each { |name, content| File.write(File.join(ARGV.first, "#{name}.rb"), content, mode: "wx") }
end
