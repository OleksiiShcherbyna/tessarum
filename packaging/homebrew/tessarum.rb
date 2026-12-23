cask "tessarum" do
  version "0.3.0"
  sha256 "cbd01a8c9bfe3c4edfb3bf1e28c09dc203c8e75d97cb13af9080c8e81538342d"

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
