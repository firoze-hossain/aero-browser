class AeroBrowser < Formula
  desc "Pure-Rust multi-process privacy-first web browser"
  homepage "https://github.com/firoze-hossain/aero-browser"
  license "MIT"
  version "0.1.0"

  depends_on "rust" => :build

  def install
    system "cargo", "install", *std_cargo_args(path: "crates/aero-app")
  end

  test do
    assert_match "Aero Browser", shell_output("#{bin}/aero --version")
  end
end
