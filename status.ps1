<#
.SYNOPSIS
    Shows what of Twistforge is running, in Docker and locally, and whether it is healthy.

.DESCRIPTION
    For the Docker Compose stack: its containers, then the health report of the host
    (GET /api/health), which says whether the host can reach the solver service and the database.
    For local mode: the solver and host processes, then the same health report.

.PARAMETER Logs
    Also show the last lines of each component's log.

.EXAMPLE
    .\status.ps1

.EXAMPLE
    .\status.ps1 -Logs
#>
param(
    [switch]$Logs
)

# Not 'Stop': Windows PowerShell would then treat a tool's progress on stderr as fatal whenever the
# output is piped. Every tool call checks $LASTEXITCODE instead.
$ProgressPreference = 'SilentlyContinue'
. (Join-Path $PSScriptRoot 'tools\run\common.ps1')
Set-Location $Root

Write-Step 'Docker Compose stack'
if (-not (Test-DockerEngine)) {
    Write-Host '  the Docker engine is not running.' -ForegroundColor Gray
} else {
    $containers = docker compose ps -q
    if (-not $containers) {
        Write-Host '  not running.' -ForegroundColor Gray
    } else {
        docker compose ps --format 'table {{.Service}}\t{{.Status}}\t{{.Ports}}'
        Show-Health (Get-DockerHostPort)
        if ($Logs) { docker compose logs --tail 10 }
    }
}

Write-Step 'Local processes'
$components = Get-LocalComponents
if (-not $components) {
    Write-Host '  not running.' -ForegroundColor Gray
} else {
    foreach ($component in $components) {
        $note = ''
        if (-not $component.Ours) { $note = ' (not Twistforge!)' }
        Write-Host ("  {0,-9} pid {1}, port {2}, {3}{4}" -f $component.Name, $component.Id, $component.Port, $component.Process, $note)
    }
    if ($components | Where-Object { $_.Name -eq 'host' }) { Show-Health $LocalHostPort }
    if ($Logs) {
        foreach ($log in Get-ChildItem $RunDir -Filter '*.log' -ErrorAction SilentlyContinue) {
            Write-Host "  --- $($log.Name)" -ForegroundColor Gray
            Get-Content $log.FullName -Tail 10
        }
    }
}
