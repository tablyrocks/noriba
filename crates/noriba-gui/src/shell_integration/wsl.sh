if [ -n "$BASH_VERSION" ]; then
  _noriba_preexec() {
    printf '\e]133;E;cmd=%s\e\\' "$BASH_COMMAND"
    printf '\e]133;C\e\\'
    _noriba_saw_exec=1
  }
  _noriba_precmd() {
    local exit_code=$?
    if [ -n "$_noriba_saw_exec" ]; then
      printf '\e]133;D;%d\e\\' "$exit_code"
      _noriba_saw_exec=
    fi
    printf '\e]7;file://%s%s\e\\' "$HOSTNAME" "$PWD"
    if [ "$PWD" != "$_noriba_last_pwd" ]; then
      _noriba_last_pwd="$PWD"
      _b="${PWD##*/}"
      printf '\e]0;%s\a' "${_b:-/}"
    fi
  }
  case ":$PROMPT_COMMAND:" in *:_noriba_precmd:*) ;;
    *) PROMPT_COMMAND="_noriba_precmd${PROMPT_COMMAND:+;$PROMPT_COMMAND}" ;;
  esac
  case "$PS1" in *'133;A'*) ;;
    *) PS1='\[\e]133;A\e\\\]'"$PS1"'\[\e]133;B\e\\\]' ;;
  esac
  trap '_noriba_preexec' DEBUG
elif [ -n "$ZSH_VERSION" ]; then
  _noriba_preexec() {
    printf '\e]133;E;cmd=%s\e\\' "$1"
    printf '\e]133;C\e\\'
    _noriba_saw_exec=1
  }
  _noriba_precmd() {
    local exit_code=$?
    if [ -n "$_noriba_saw_exec" ]; then
      printf '\e]133;D;%d\e\\' "$exit_code"
      _noriba_saw_exec=
    fi
    printf '\e]7;file://%s%s\e\\' "$HOST" "$PWD"
    if [ "$PWD" != "$_noriba_last_pwd" ]; then
      _noriba_last_pwd="$PWD"
      _b="${PWD##*/}"
      printf '\e]0;%s\a' "${_b:-/}"
    fi
  }
  autoload -Uz add-zsh-hook 2>/dev/null && add-zsh-hook precmd _noriba_precmd \
    || precmd_functions+=(_noriba_precmd)
  add-zsh-hook preexec _noriba_preexec 2>/dev/null \
    || preexec_functions+=(_noriba_preexec)
  case "$PS1" in *'133;A'*) ;;
    *) PS1='%{'$'\e''\]133;A'$'\e''\\%\}'"$PS1"'%{'$'\e''\]133;B'$'\e''\\%\}' ;;
  esac
fi
clear
