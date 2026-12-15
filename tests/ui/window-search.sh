# plans/0006: KWin's window search (/WindowsRunner, KRunner's "Windows") lists
# only normal windows, and KWin types a layer surface by its namespace. zee's
# own surfaces must not show up when searching for "zee".
requires kwin
step no-shell-surfaces
sleep 1
matches=$(busctl --user --json=short call org.kde.KWin /WindowsRunner org.kde.krunner1 Match s zee)
echo "$matches" >"$dir/matches.json"
[[ "$matches" == *'"data":[[]]'* || "$matches" == *'"data":[]'* ]] ||
    fail "the window search lists zee's surfaces: $matches"
