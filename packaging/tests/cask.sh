#!/usr/bin/env bash
# packaging/homebrew: what bump-cask.sh writes into the tap, and what the cask itself says.
# The cask is read with stand-ins for Homebrew's words, not by Homebrew: also run `brew style`
# and `brew audit` on a Mac. Usage: packaging/tests/cask.sh
# shellcheck source=lib.sh
source "$(dirname "$0")/lib.sh"
make_repo
TAP="$T/tap"
CASK="$TAP/Casks/notes-backdrop.rb"
BUMP=packaging/homebrew/bump-cask.sh
mkdir -p "$TAP"
dmg() { DMG="$T/Notes-Backdrop-$1.dmg"; echo "$1" >"$DMG"; }

dmg 1.0.0-beta.2
run "a first cask is made from the template" 0 "version 1.0.0-beta.2" $BUMP 1.0.0-beta.2 "$DMG" "$TAP"
check "without the template's header" test "$(head -n 1 "$CASK")" = 'cask "notes-backdrop" do'
check "with the DMG's checksum" grep -q "$(shasum -a 256 "$DMG" | cut -d' ' -f1)" "$CASK"

T_CASK="$REPO/packaging/homebrew/notes-backdrop.rb"
awk '{print} /^  zap trash: \[/ {print "    \"~/Library/New\","}' "$T_CASK" >"$T/c" && cp "$T/c" "$T_CASK"
dmg 1.0.0
run "a stable version replaces a beta" 0 "version 1.0.0" $BUMP v1.0.0 "$DMG" "$TAP"
check "a change to the template reaches the tap" grep -q 'Library/New' "$CASK"

cp "$CASK" "$T/before"
dmg 1.1.0-beta.1
run "a beta after a stable version is left out" 0 "left alone" $BUMP 1.1.0-beta.1 "$DMG" "$TAP"
check "and the cask doesn't change" cmp -s "$CASK" "$T/before"

# filter_map needs Ruby 2.7; macOS's own is 2.6, and Homebrew brings a newer one.
if ! ruby -e 'exit(RUBY_VERSION >= "2.7" ? 0 : 1)' 2>/dev/null; then
  echo "skip  reading the cask (needs Ruby 2.7)"
  finish_tests
  exit 0
fi
cat >"$T/read.rb" <<'RB'
# Prints the version livecheck finds for "tag,prerelease,draft" arguments, then the zap list.
$rel = ARGV[1..].map { |a| t, p, d = a.split(","); { "tag_name" => t, "prerelease" => p == "1", "draft" => d == "1" } }
def cask(_) = yield
def livecheck = yield
def regex(r) = ($re = r)
def strategy(_, &b) = puts("found: #{b.call($rel, $re).join(" ")}")
def zap(trash:) = puts(trash.map { |t| "zap: #{t}" })
def version(v = nil) = v || "0"
%i[sha256 url name desc homepage auto_updates depends_on app uninstall].each { |m| define_method(m) { |*, **| } }
src = File.read(ARGV[0]).gsub("/Applications/", "#{ENV["HOME"]}/Applications/").gsub('{,#{Dir.home}}', "")
eval(src)
RB
export HOME="$T/home"
mkdir -p "$HOME/Applications"
C="$SRC/packaging/homebrew/notes-backdrop.rb"
run "livecheck finds a beta while there are only betas" 0 "found: 1.0.0-beta.2" ruby "$T/read.rb" "$C" v1.0.0-beta.2,1 appcast,1 v9.0.0,0,1
run "and only stable versions after that" 0 "found: 1.0.0" ruby "$T/read.rb" "$C" v1.1.0-beta.1,1 v1.0.0,0 v1.0.0-beta.2,1 appcast,1
check "(no beta in the list)" test "$(grep -c beta "$LOG")" = 0
check "zap takes the updater's cookies" grep -q 'notesbackdrop.binarycookies' "$LOG"
check "zap takes the old name's folder" grep -q 'zap: .*/Constellate' "$LOG"
mkdir "$HOME/Applications/Constellate.app"
run "zap runs with the old app installed" 0 "zap: " ruby "$T/read.rb" "$C"
check "and leaves that app's folder alone" test "$(grep -c Constellate "$LOG")" = 0
finish_tests
