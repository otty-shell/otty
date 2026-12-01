# ==============================
# OTTY Zsh integration: .zshenv
# ==============================
#
# OTTY starts zsh with ZDOTDIR naming its own integration folder, so zsh
# reads this file, written there as `.zshenv`, first. It is the only file
# zsh reads from that folder:
#
# 1. It puts ZDOTDIR back to the user's own value, or unsets it when the
#    user had none, so zsh reads the user's .zprofile, .zshrc and .zlogin
#    from their normal place, and nothing started from the tab sees
#    OTTY's folder.
# 2. It reads the user's own .zshenv.
# 3. In an interactive shell it loads the OTTY hooks (zsh-hooks.zsh, next to
#    this file) at the first prompt, after the user's .zshrc and .zlogin.

builtin typeset -g _otty_integration_dir=$ZDOTDIR

if [[ -n ${OTTY_ORIG_ZDOTDIR+set} ]]; then
  builtin export ZDOTDIR=$OTTY_ORIG_ZDOTDIR
  builtin unset OTTY_ORIG_ZDOTDIR
else
  builtin unset ZDOTDIR
fi

{
  if [[ -r ${ZDOTDIR:-$HOME}/.zshenv ]]; then
    builtin source -- "${ZDOTDIR:-$HOME}/.zshenv"
  fi
} always {
  if [[ -o interactive ]]; then
    # Runs once, at the first prompt, so the user's .zshrc and .zlogin
    # (oh-my-zsh, powerlevel10k, starship) have set their own hooks and
    # prompt by then: it takes itself off the hooks, loads OTTY's, which
    # go after the user's, and reports that first prompt, which they
    # missed. Hooks are only added and removed with add-zsh-hook, never
    # by setting the whole list.
    _otty_load_hooks() {
      add-zsh-hook -d precmd _otty_load_hooks
      builtin unfunction _otty_load_hooks

      if [[ -r $_otty_integration_dir/zsh-hooks.zsh ]]; then
        builtin source -- "$_otty_integration_dir/zsh-hooks.zsh"
        (( ${+functions[_otty_precmd]} )) && _otty_precmd
      fi
      builtin unset _otty_integration_dir
    }
    builtin autoload -Uz add-zsh-hook
    add-zsh-hook precmd _otty_load_hooks
  else
    builtin unset _otty_integration_dir
  fi
}
