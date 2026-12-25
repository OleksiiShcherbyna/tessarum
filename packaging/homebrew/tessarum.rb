cask "tessarum" do
  version "0.5.0"
  sha256 "4fa30e558cfc4660cb6f8b711a08eefef63b486914494accca9620b84d437d1d"

  url "https://github.com/OleksiiShcherbyna/tessarum/releases/download/v#{version}/Tessarum-#{version}-macos-arm64.dmg"
  name "Tessarum"
  desc "Terminal with SSH, SFTP and coding agents"
  homepage "https://github.com/OleksiiShcherbyna/tessarum"

  depends_on arch: :arm64
  depends_on macos: ">= :big_sur"

  app "Tessarum.app"

  zap trash: "~/Library/Application Support/tessarum"

  caveats <<~EOS
    Tessarum is not notarized by Apple yet. If macOS refuses to open it:
      xattr -dr com.apple.quarantine /Applications/Tessarum.app
  EOS
end
