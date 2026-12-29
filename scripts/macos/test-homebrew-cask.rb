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

template = step.fetch("run")[/cat > "Casks\/\$\{cask\}\.rb" <<EOF\n(.*?)\nEOF/m, 1]
raise "Homebrew cask heredoc not found" unless template

[
  ["con-beta", "con Beta", "0.1.0-beta.142", ".beta"],
  ["con", "con", "0.1.0", ""],
].each do |token, app_name, version, bundle_suffix|
  values = {
    "cask" => token,
    "app_name" => app_name,
    "version" => version,
    "dmg_prefix" => app_name.tr(" ", "-"),
    "arm64_sha" => "a" * 64,
    "x86_64_sha" => "b" * 64,
    "bundle_suffix" => bundle_suffix,
  }
  channel = token == "con" ? "stable" : "beta"
  setup = step.fetch("run")[/dmg_prefix=.*?(?=# Clone tap)/m]
  content, status = Open3.capture2(values.merge("channel" => channel), "bash", "-eu", "-c",
                                  "#{setup}\ncat <<EOF\n#{template}\nEOF")
  raise "Template expansion failed" unless status.success?
  raise "Shared config must survive channel changes" if content.include?("~/.config/con")
  raise "Unexpanded shell variable" if content.include?("${")
  raise "CLI artifact missing" unless content.include?('target: "con-cli"')

  { arm: ["arm64", "a"], intel: ["x86_64", "b"] }.each do |arch, (suffix, digest)|
    # This evaluates cask metadata only; it does not build or execute binaries.
    Homebrew::SimulateSystem.with(arch: arch) do
      cask = Cask::CaskLoader::FromContentLoader.new(content).load(config: nil)
      raise "Wrong cask token" unless cask.token == token
      raise "Wrong cask version" unless cask.version.to_s == version
      raise "Cask must remain macOS-only" unless cask.depends_on.requires_macos?
      expected_url = "https://github.com/nowledge-co/con-terminal/releases/download/" \
                     "v#{version}/#{values.fetch('dmg_prefix')}-#{version}-macos-#{suffix}.dmg"
      raise "Wrong architecture URL" unless cask.url.to_s == expected_url
      raise "Wrong architecture checksum" unless cask.sha256.to_s == digest * 64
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
