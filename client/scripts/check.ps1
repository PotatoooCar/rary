# Pre-change / pre-commit checks for Rary.
# Run from anywhere: .\client\scripts\check.ps1
$ErrorActionPreference = 'Stop'
$client = Split-Path $PSScriptRoot -Parent
$repo = Split-Path $client -Parent

# gnullvm + clang toolchain (no MSVC on this machine)
$env:PATH = "$env:USERPROFILE\.cargo\bin;D:\Windhawk\Compiler\bin;D:\Dev-Cpp\TDM-GCC-64\bin;$env:PATH"
$env:CC_x86_64_pc_windows_gnullvm = 'clang.exe'
$env:CFLAGS_x86_64_pc_windows_gnullvm = '--target=x86_64-w64-mingw32'

function Step($name, [scriptblock]$run) {
    Write-Host "== $name" -ForegroundColor Cyan
    Push-Location $client
    try {
        & $run
        if ($LASTEXITCODE -ne 0) { throw "$name failed (exit $LASTEXITCODE)" }
    } finally { Pop-Location }
}

# Optional: rustfmt / clippy are not available on every toolchain (e.g. gnullvm mirror).
# Run them when installed; CI with the standard toolchain enforces them.
if (rustup component list --installed | Select-String -Quiet rustfmt) {
    Step 'fmt' { cargo fmt --all -- --check }
} else {
    Write-Host "== fmt skipped (rustfmt not installed)" -ForegroundColor DarkYellow
}

Step 'check (zero warnings)' { cargo check --workspace }

if (rustup component list --installed | Select-String -Quiet clippy) {
    Step 'clippy' { cargo clippy --workspace -- -D warnings }
} else {
    Write-Host "== clippy skipped (component not installed)" -ForegroundColor DarkYellow
}

# Skip the one test that requires scheduling a reboot-delete of a loaded DLL,
# which local non-admin / security software can block. CI runs all tests.
Step 'tests' { cargo test -p rid-core -- --skip purging_a_batch_with_a_file_in_use_leaves_nothing_behind_in_quarantine }

Write-Host "== staged files" -ForegroundColor Cyan
Push-Location $repo
try {
    $staged = git diff --cached --name-only
    if ($staged) {
        $bad = $staged | Where-Object { $_ -match '(^|/)(target|dist|node_modules)/|\.(log|exe|dll|pdb|tmp|bak)$' }
        if ($bad) { throw "staged build artifacts / logs:`n$($bad -join "`n")" }
        Write-Host "staged: $($staged.Count) files, clean" -ForegroundColor Green
    } else {
        Write-Host "nothing staged" -ForegroundColor DarkGray
    }
} finally { Pop-Location }

Write-Host "ALL CHECKS PASSED" -ForegroundColor Green
