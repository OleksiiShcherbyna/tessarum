cask "tessarum" do
  version "0.2.3"
  sha256 "6cbe8ff6ccc377a22342a613d8f08c4519e6557c1eae5cadb89b9fa2e6addb5a"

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
