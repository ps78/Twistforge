<#
.SYNOPSIS
    Starts Twistforge: the host, the solver service and (in Docker) the database.

.DESCRIPTION
    By default the whole stack runs in Docker Compose, as in production: http://localhost:8080
    (HOST_PORT in .env). Starts Docker Desktop if its engine is not running, and creates .env with a
    random database password if there is none yet.

    With -Local the solver and the host run natively instead, in the background, for development:
    the host on http://localhost:5180, the solver on 127.0.0.1:8091, no database. Their logs go to
    .run\. This needs the Rust, .NET and pnpm toolchains (see engine\README.md).

    Safe to re-run: components that are already up are left alone. Stop with .\stop.ps1, inspect
    with .\status.ps1.

.PARAMETER Local
    Run the solver and host natively instead of in Docker.

.PARAMETER NoBuild
    Start what was built last time instead of building first.

.PARAMETER Open
    Open the app in the default browser once it is up.

.EXAMPLE
    .\start.ps1

.EXAMPLE
    .\start.ps1 -Local -Open
#>
param(
    [switch]$Local,
    [switch]$NoBuild,
    [switch]$Open
)

# Not 'Stop': Windows PowerShell would then treat a tool's progress on stderr as fatal whenever the
# output is piped. Every tool call checks $LASTEXITCODE instead.
$ProgressPreference = 'SilentlyContinue'
. (Join-Path $PSScriptRoot 'tools\run\common.ps1')
Set-Location $Root

function Start-Docker {
    Write-Step 'Docker engine'
    if (-not (Test-DockerEngine)) {
        Write-Host '    not running, starting Docker Desktop (this can take a minute)...'
        Start-Process (Join-Path $env:ProgramFiles 'Docker\Docker\Docker Desktop.exe')
        $deadline = (Get-Date).AddMinutes(3)
        while (-not (Test-DockerEngine)) {
            if ((Get-Date) -gt $deadline) { Write-Fail 'the Docker engine did not start within 3 minutes.'; exit 1 }
            Start-Sleep -Seconds 3
        }
    }

    $envFile = Join-Path $Root '.env'
    if (-not (Test-Path $envFile)) {
        Write-Step 'Creating .env with a random database password'
        $bytes = New-Object byte[] 24
        [System.Security.Cryptography.RandomNumberGenerator]::Create().GetBytes($bytes)
        $password = -join ($bytes | ForEach-Object { $_.ToString('x2') })
        # No BOM: Compose would read it as part of the first variable's name.
        [System.IO.File]::WriteAllText($envFile, "POSTGRES_PASSWORD=$password`n")
    }

    # --progress plain: the output is piped to Out-Host below, so it is not a console, and Compose's
    # interactive renderer then fails with "failed to get console: The handle is invalid."
    $arguments = @('compose', '--progress', 'plain', 'up', '-d', '--wait')
    if (-not $NoBuild) {
        $arguments += '--build'
        Write-Step 'Building the images and starting the stack (the first build takes several minutes)'
    } else {
        Write-Step 'Starting the stack'
    }
    # Out-Host: a tool's output must reach the console, not become part of this function's result.
    & docker @arguments | Out-Host
    if ($LASTEXITCODE -ne 0) { Write-Fail 'docker compose up failed (see above).'; exit 1 }
    return Get-DockerHostPort
}

function Invoke-Checked([string]$What, [scriptblock]$Command) {
    & $Command | Out-Host
    if ($LASTEXITCODE -ne 0) { Write-Fail "$What failed (see above)."; exit 1 }
}

function Start-Local {
    if (-not $NoBuild) {
        Write-Step 'Building the engine to WebAssembly and the PWA into the host'
        Push-Location (Join-Path $Root 'ui')
        try {
            if (-not (Test-Path 'node_modules')) { Invoke-Checked 'pnpm install' { pnpm install --frozen-lockfile } }
            Invoke-Checked 'the UI build' { pnpm build }
        } finally {
            Pop-Location
        }
        Write-Step 'Building the solver service'
        Invoke-Checked 'cargo build (if it cannot link msvcrt.lib, see engine\README.md)' {
            cargo build --release -p twistforge-service
        }
        Write-Step 'Building the host'
        Invoke-Checked 'dotnet build' { dotnet build (Join-Path $LocalHostDir 'Api.Host.csproj') -v quiet -nologo }
    }

    New-Item -ItemType Directory -Force -Path $RunDir | Out-Null
    $running = Get-LocalComponents

    if ($running | Where-Object { $_.Name -eq 'solver' }) {
        Write-Step "Solver already running on 127.0.0.1:$LocalSolverPort"
    } else {
        if (-not (Test-Path $LocalSolverExe)) { Write-Fail "no solver build at $LocalSolverExe; run without -NoBuild."; exit 1 }
        Write-Step "Starting the solver on 127.0.0.1:$LocalSolverPort"
        Start-Process -FilePath $LocalSolverExe -ArgumentList "127.0.0.1:$LocalSolverPort" -WindowStyle Hidden `
            -RedirectStandardOutput (Join-Path $RunDir 'solver.log') -RedirectStandardError (Join-Path $RunDir 'solver.err.log')
    }

    if ($running | Where-Object { $_.Name -eq 'host' }) {
        Write-Step "Host already running on http://localhost:$LocalHostPort"
    } else {
        if (-not (Test-Path $LocalHostExe)) { Write-Fail "no host build at $LocalHostExe; run without -NoBuild."; exit 1 }
        Write-Step "Starting the host on http://localhost:$LocalHostPort"
        # Start-Process in Windows PowerShell cannot pass environment variables, but the child
        # inherits this process's, so set them for the duration of the call.
        $saved = @{ ASPNETCORE_ENVIRONMENT = $env:ASPNETCORE_ENVIRONMENT; ASPNETCORE_URLS = $env:ASPNETCORE_URLS }
        $env:ASPNETCORE_ENVIRONMENT = 'Development'
        $env:ASPNETCORE_URLS = "http://localhost:$LocalHostPort"
        try {
            # The working directory is the content root, which is where wwwroot is found.
            Start-Process -FilePath $LocalHostExe -WorkingDirectory $LocalHostDir -WindowStyle Hidden `
                -RedirectStandardOutput (Join-Path $RunDir 'host.log') -RedirectStandardError (Join-Path $RunDir 'host.err.log')
        } finally {
            $env:ASPNETCORE_ENVIRONMENT = $saved.ASPNETCORE_ENVIRONMENT
            $env:ASPNETCORE_URLS = $saved.ASPNETCORE_URLS
        }
    }
    return $LocalHostPort
}

if ($Local) { $port = Start-Local } else { $port = Start-Docker }

Write-Step 'Waiting for the health check'
$health = Wait-Health $port
Show-Health $port
if (-not $health -or -not $health.solver.reachable) {
    if ($Local) { Write-Fail "not healthy; the logs are in $RunDir." } else { Write-Fail 'not healthy; see "docker compose logs".' }
    exit 1
}
if ($Open) { Start-Process "http://localhost:$port" }
