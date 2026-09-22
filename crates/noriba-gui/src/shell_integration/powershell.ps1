# noriba shell integration script (OSC 7 + OSC 133 unified, v0.4.6).
# Injected verbatim into the -Command payload after the UTF-8 encoding
# assignment. Never edit these globals manually; they are managed by the
# prompt hook installed below.
$global:_noribaLastPath = ''
$global:_noribaSawExec = $false
$noribaOldPrompt = $Function:prompt

function prompt {
  # OSC 133 D: report the previous command's exit status. Skipped on the
  # very first prompt because no command has run yet.
  if ($global:_noribaSawExec) {
    $exitCode = if ($?) { 0 } else { if ($LASTEXITCODE) { $LASTEXITCODE } else { 1 } }
    [Console]::Out.Write("$([char]27)]133;D;$exitCode$([char]27)\")
    $global:_noribaSawExec = $false
  }

  # OSC 133 A: prompt drawing about to begin.
  [Console]::Out.Write("$([char]27)]133;A$([char]27)\")

  # OSC 7: current working directory (v0.3.2 behaviour preserved).
  $p = (Get-Location).Path
  $h = [System.Net.Dns]::GetHostName()
  [Console]::Out.Write("$([char]27)]7;file://$h$p$([char]27)\")
  if ($p -ne $global:_noribaLastPath) {
    $global:_noribaLastPath = $p
    $Host.UI.RawUI.WindowTitle = (Split-Path $p -Leaf)
  }

  # Run the user's original prompt (oh-my-posh, starship, hand-written,
  # or PowerShell's default).
  $result = & $noribaOldPrompt

  # OSC 133 B: prompt draw complete, awaiting input.
  [Console]::Out.Write("$([char]27)]133;B$([char]27)\")
  return $result
}

# OSC 133 C + E: override Enter binding to emit the command line before
# accepting it. PSReadLine may be absent in stripped-down environments;
# fall through to degraded mode (A/B/D only) if the module is missing.
try {
  Set-PSReadLineKeyHandler -Chord Enter -ScriptBlock {
    $line = $null; $cursor = $null
    [Microsoft.PowerShell.PSConsoleReadLine]::GetBufferState([ref]$line, [ref]$cursor)
    if ($line) {
      [Console]::Out.Write("$([char]27)]133;E;cmd=$line$([char]27)\")
    }
    [Console]::Out.Write("$([char]27)]133;C$([char]27)\")
    $global:_noribaSawExec = $true
    [Microsoft.PowerShell.PSConsoleReadLine]::AcceptLine()
  }
} catch {
  # Degraded mode: SessionStatus will still transition via A/B/D but the
  # command string on Running/Finished will be None.
}
