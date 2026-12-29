# Sourced by the scripts that write to a home. It changes no file.
# Print the real path of $1 if make_home.py made it, and fail for any other.
sandbox_home() {
  local home real
  home=$(realpath "$1") real=$(realpath -m "$HOME/.ariadne")
  case "$home/" in "$real"/*) echo "refusing the real home $home" >&2; return 2 ;; esac
  if [ ! -f "$home/.performance-review" ]; then
    echo "refusing $home: make_home.py did not make it" >&2
    return 2
  fi
  echo "$home"
}
