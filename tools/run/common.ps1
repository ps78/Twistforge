# Shared by start.ps1, stop.ps1 and status.ps1 at the repository root. Dot-source it; it defines
# paths, ports and a few helpers, and does nothing on its own. Windows PowerShell 5.1 compatible.

$Root = Split-Path -Parent (Split-Path -Parent $PSScriptRoot)
$RunDir = Join-Path $Root '.run'                      # local-mode logs (gitignored)

# Local mode: the ports the host's Development settings expect (server/Api.Host/appsettings.Development.json).
$LocalHostPort = 5180
$LocalSolverPort = 8091
$LocalSolverExe = Join-Path $Root 'target\release\twistforge-service.exe'
$LocalHostDir = Join-Path $Root 'server\Api.Host'
$LocalHostExe = Join-Path $LocalHostDir 'bin\Debug\net10.0\Twistforge.Api.Host.exe'

function Write-Step([string]$Text) { Write-Host "==> $Text" -ForegroundColor Cyan }
function Write-Fail([string]$Text) { Write-Host "ERROR: $Text" -ForegroundColor Red }

# The port Compose publishes the host on: HOST_PORT from .env, else 8080 (docker-compose.yml).
function Get-DockerHostPort {
    $envFile = Join-Path $Root '.env'
    if (Test-Path $envFile) {
        foreach ($line in Get-Content $envFile) {
            if ($line -match '^\s*HOST_PORT\s*=\s*(\d+)\s*$') { return [int]$Matches[1] }
        }
    }
    return 8080
}

function Test-DockerEngine {
    # Windows PowerShell turns redirected stderr of a native command into an error, which under
    # ErrorActionPreference=Stop would throw instead of answering "no".
    $ErrorActionPreference = 'Continue'
    docker info *> $null
    return ($LASTEXITCODE -eq 0)
}

# GET /api/health, or $null if nothing answers within a few seconds.
function Get-Health([int]$Port) {
    try {
        return Invoke-RestMethod -Uri "http://localhost:$Port/api/health" -TimeoutSec 3
    } catch {
        return $null
    }
}

# Polls the health endpoint until the solver is reachable, or gives up after $Seconds.
function Wait-Health([int]$Port, [int]$Seconds = 60) {
    $deadline = (Get-Date).AddSeconds($Seconds)
    while ((Get-Date) -lt $deadline) {
        $health = Get-Health $Port
        if ($health -and $health.solver.reachable) { return $health }
        Start-Sleep -Milliseconds 500
    }
    return Get-Health $Port
}

# Prints a health report as aligned lines.
function Show-Health([int]$Port) {
    $health = Get-Health $Port
    if (-not $health) {
        Write-Host "  host      not answering on http://localhost:$Port" -ForegroundColor Yellow
        return
    }
    Write-Host "  host      ok, http://localhost:$Port" -ForegroundColor Green
    if ($health.solver.reachable) {
        Write-Host "  solver    ok, $($health.solver.engine.name) $($health.solver.engine.version)" -ForegroundColor Green
    } else {
        Write-Host '  solver    unreachable' -ForegroundColor Yellow
    }
    $color = 'Green'
    if ($health.database -eq 'unreachable') { $color = 'Yellow' }
    if ($health.database -eq 'not configured') { $color = 'Gray' }
    Write-Host "  database  $($health.database)" -ForegroundColor $color
}

# The local-mode processes that are running: whatever listens on the two local ports, provided it
# is one of this repository's binaries (so a stranger on the port is reported, never killed).
function Get-LocalComponents {
    $components = @()
    foreach ($entry in @(@{ Name = 'solver'; Port = $LocalSolverPort }, @{ Name = 'host'; Port = $LocalHostPort })) {
        $owners = Get-NetTCPConnection -LocalPort $entry.Port -State Listen -ErrorAction SilentlyContinue |
            Select-Object -ExpandProperty OwningProcess -Unique
        foreach ($owner in $owners) {
            $process = Get-Process -Id $owner -ErrorAction SilentlyContinue
            if (-not $process) { continue }
            $ours = $process.Path -and $process.Path.StartsWith($Root, [System.StringComparison]::OrdinalIgnoreCase)
            $components += [pscustomobject]@{
                Name    = $entry.Name
                Port    = $entry.Port
                Id      = $process.Id
                Process = $process.ProcessName
                Ours    = [bool]$ours
            }
        }
    }
    return $components
}
