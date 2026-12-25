cask "tessarum" do
  version "0.4.1"
  sha256 "e5d5ef2a7b27ef8883db44f28a3838187b6a8a428765a2957bdbe706406de28e"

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
