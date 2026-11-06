<#
.SYNOPSIS
    Stops Twistforge, in Docker and locally.

.DESCRIPTION
    Stops whatever .\start.ps1 started: the Docker Compose stack (containers and networks; the
    database volume is kept) and the local-mode solver and host processes. Only this repository's
    own binaries are stopped; anything else holding a local port is reported and left alone.

.PARAMETER Docker
    Stop only the Docker Compose stack.

.PARAMETER Local
    Stop only the local-mode processes.

.PARAMETER RemoveData
    Also delete the database volume. Everything stored in the database is lost.

.EXAMPLE
    .\stop.ps1

.EXAMPLE
    .\stop.ps1 -Docker -RemoveData
#>
param(
    [switch]$Docker,
    [switch]$Local,
    [switch]$RemoveData
)

# Not 'Stop': Windows PowerShell would then treat a tool's progress on stderr as fatal whenever the
# output is piped. Every tool call checks $LASTEXITCODE instead.
. (Join-Path $PSScriptRoot 'tools\run\common.ps1')
Set-Location $Root

# Neither switch means both.
$stopDocker = $Docker -or -not $Local
$stopLocal = $Local -or -not $Docker

if ($stopDocker) {
    Write-Step 'Docker Compose stack'
    if (-not (Test-DockerEngine)) {
        Write-Host '    the Docker engine is not running, so neither is the stack.'
    } else {
        $arguments = @('compose', 'down')
        if ($RemoveData) { $arguments += '--volumes' }
        & docker @arguments | Out-Host
        if ($LASTEXITCODE -ne 0) { Write-Fail 'docker compose down failed (see above).'; exit 1 }
    }
}

if ($stopLocal) {
    Write-Step 'Local processes'
    $components = Get-LocalComponents
    if (-not $components) { Write-Host '    none running.' }
    foreach ($component in $components) {
        if ($component.Ours) {
            Write-Host "    stopping the $($component.Name) ($($component.Process), pid $($component.Id))"
            Stop-Process -Id $component.Id -Force -Confirm:$false
        } else {
            Write-Host "    port $($component.Port) is held by $($component.Process) (pid $($component.Id)), which is not part of Twistforge; left alone." -ForegroundColor Yellow
        }
    }
}
