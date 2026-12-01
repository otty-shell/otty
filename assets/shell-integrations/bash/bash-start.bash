# ================================
# OTTY Bash integration: the start
# ================================
#
# OTTY starts bash as a login shell in POSIX mode (`bash --posix -l`) with
# ENV naming this file. A login bash ignores `--rcfile`, and a bash in
# POSIX mode reads only the file ENV names, so this file is the first one
# bash reads. It does what bash would have done itself, then loads the
# OTTY hooks (bash-hooks.bash, next to this file):
#
# 1. It unsets ENV, or puts back the user's own (OTTY_BASH_ENV), so no
#    shell started from the tab reads this file.
# 2. It turns POSIX mode off. In POSIX mode bash keeps its history in
#    ~/.sh_history when HISTFILE was not given, so it is set back to
#    ~/.bash_history then.
# 3. It reads the start files: for a login shell /etc/profile and the
#    first of ~/.bash_profile, ~/.bash_login and ~/.profile; else the
#    system bashrc and ~/.bashrc.
# 4. It loads the hooks.

builtin declare _otty_hooks="${ENV%/*}/bash-hooks.bash"

builtin unset ENV
if [[ -n ${OTTY_BASH_ENV+set} ]]; then
  builtin export ENV="$OTTY_BASH_ENV"
  builtin unset OTTY_BASH_ENV
fi

# A HISTFILE given to bash is exported; the one POSIX mode sets is not.
case "$(builtin declare -p HISTFILE 2>/dev/null)" in
  "declare -x"*) ;;
  *) HISTFILE="$HOME/.bash_history" ;;
esac
builtin set +o posix
builtin shopt -u inherit_errexit 2>/dev/null

if builtin shopt -q login_shell; then
  if [[ -r /etc/profile ]]; then
    builtin source /etc/profile
  fi
  for _otty_file in "$HOME/.bash_profile" "$HOME/.bash_login" "$HOME/.profile"; do
    if [[ -r $_otty_file ]]; then
      builtin source "$_otty_file"
      break
    fi
  done
else
  # Where the system bashrc is depends on how bash was built.
  for _otty_file in /etc/bash.bashrc /etc/bash/bashrc /etc/bashrc; do
    if [[ -r $_otty_file ]]; then
      builtin source "$_otty_file"
      break
    fi
  done
  if [[ -r $HOME/.bashrc ]]; then
    builtin source "$HOME/.bashrc"
  fi
fi
builtin unset _otty_file

if [[ -r $_otty_hooks ]]; then
  builtin source "$_otty_hooks"
fi
builtin unset _otty_hooks
