# A stand in for Homebrew in the packaging tests: checks a package against the
# formula's digest, does what the formula's `install` says in a folder of its
# own, and prints the caveats, as `brew install` does. It knows only what
# tfii's formula uses, so a formula that uses more fails here until this
# learns it. TFII_TEST_MACOS is the version of macOS it is to be on.
#
#     ruby stand-in-homebrew.rb FORMULA PACKAGE PREFIX

require "digest"
require "fileutils"
require "pathname"
require "tmpdir"

class Pathname
  def install(*sources)
    mkpath
    sources.flatten.each { |source| FileUtils.mv(source, self) }
  end

  def write_exec_script(*targets)
    mkpath
    targets.each do |target|
      (self/target.basename).write("#!/bin/bash\nexec \"#{target}\" \"$@\"\n")
      (self/target.basename).chmod(0555)
    end
  end

  def install_symlink(*sources)
    mkpath
    sources.each { |source| FileUtils.ln_s(source.relative_path_from(self), self) }
  end
end

# A version compared number by number, as Homebrew compares it.
MacOSVersion = Struct.new(:text) do
  def <(other)
    (text.split(".").map(&:to_i) <=> other.split(".").map(&:to_i)).negative?
  end
end

module MacOS
  def self.full_version
    MacOSVersion.new(ENV.fetch("TFII_TEST_MACOS"))
  end
end

class Formula
  @stated = {}

  class << self
    attr_reader :stated

    def inherited(formula)
      super
      formula.instance_variable_set(:@stated, { depends_on: [] })
    end

    [:desc, :homepage, :url, :version, :sha256, :license].each do |name|
      define_method(name) { |value| stated[name] = value }
    end

    def depends_on(needed)
      stated[:depends_on] << needed
    end

    def test(&block)
      stated[:test] = block
    end
  end

  def initialize(root)
    @root = Pathname.new(root)
  end

  def prefix
    @root/"Cellar/tfii"/self.class.stated.fetch(:version)
  end

  def opt_prefix
    @root/"opt/tfii"
  end

  def bin
    prefix/"bin"
  end

  def libexec
    prefix/"libexec"
  end

  def opt_libexec
    opt_prefix/"libexec"
  end

  def odie(reason)
    abort "Error: #{reason}"
  end
end

formula_path, package_path, root = ARGV
load File.expand_path(formula_path)
package_path = File.expand_path(package_path)
stated = Tfii.stated
unless stated.fetch(:depends_on) == [{ arch: :arm64 }, { macos: :golden_gate }]
  abort "the formula does not ask for Apple silicon and macOS 27"
end
abort "the package is not the formula's" unless Digest::SHA256.file(package_path).hexdigest == stated.fetch(:sha256)
abort "the formula has no test" unless stated.key?(:test)

FileUtils.mkdir_p(root)
formula = Tfii.new(File.realpath(root))
Dir.mktmpdir do |unpacked|
  system("tar", "-x", "-f", package_path, "-C", unpacked, exception: true)
  folders = Dir.children(unpacked)
  abort "the package holds more than one folder" unless folders.length == 1
  Dir.chdir(File.join(unpacked, folders.first)) { formula.install }
end
# Homebrew links the version in use, and its commands, at places that stay.
FileUtils.mkdir_p(formula.opt_prefix.dirname)
FileUtils.ln_s(formula.prefix, formula.opt_prefix)
FileUtils.mkdir_p(File.join(root, "bin"))
formula.bin.children.each { |command| FileUtils.ln_sf(command, File.join(root, "bin")) }
puts formula.caveats
