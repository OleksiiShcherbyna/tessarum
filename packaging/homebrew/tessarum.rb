cask "tessarum" do
  version "0.6.0"
  sha256 "be925923d749fcf2564a949f1a225bcf955d8beaa73f288ab5e398b914b584cc"

  url "https://github.com/OleksiiShcherbyna/tessarum/releases/download/v#{version}/Tessarum-#{version}-macos-arm64.dmg"
  name "Tessarum"
  desc "Terminal with SSH, SFTP and coding agents"
  homepage "https://github.com/OleksiiShcherbyna/tessarum"

  depends_on arch: :arm64
  depends_on macos: ">= :ventura"

  app "Tessarum.app"

  zap trash: "~/Library/Application Support/tessarum"

  caveats <<~EOS
    Tessarum is not notarized by Apple yet, so macOS may ask about it the first time:
    System Settings, Privacy & Security, Open Anyway. Without that question it is installed by
      curl -fsSL https://raw.githubusercontent.com/OleksiiShcherbyna/tessarum/main/install.sh | sh
  EOS
end
