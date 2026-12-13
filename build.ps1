#!/usr/bin/env pwsh
param(
    [ValidateSet('validate', 'test', 'clippy', 'coverage', 'e2e', 'build')]
    [string]$Command = 'validate'
)
$ErrorActionPreference = 'Stop'
if ($Command -eq 'build') {
    & cargo xtask validate --check
    if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
    & cargo build --release -p sessionary
} else {
    & cargo xtask $Command
}
exit $LASTEXITCODE
