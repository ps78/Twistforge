# server/

The ASP.NET Core host (.NET 11). It serves the PWA from `Api.Host/wwwroot` and owns `/api`.
The engine is not in this process: solves go to the Rust solver service over HTTP.

| Path | What |
| --- | --- |
| `Api.Host/Program.cs` | Composition: cross-origin isolation, static files, `/api`, the SPA fallback. |
| `Api.Host/Solver/` | `/api/solve`, `/api/solve/jobs/{id}/events`, `/api/solve/jobs/{id}`: forwarded verbatim to the service, the event stream unbuffered. Unreachable service → 502. |
| `Api.Host/Health/` | `/api/health`: the host, the solver (its engine version, and whether its optimal 3×3×3 tables are `loading`, `ready` or `unavailable: …`), the database. Always 200. |
| `Api.Host/CrossOriginIsolation.cs` | COOP/COEP on every response, which threads in the WASM engine will need. |
| `Api.Host.Tests/` | In-memory host (`WebApplicationFactory`) with a fake solver service. |

An unknown `/api/...` path is a 404, never the PWA shell.

## Configuration

| Key | Default | Notes |
| --- | --- | --- |
| `Solver:BaseUrl` | `http://solver:8080` (Development: `http://127.0.0.1:8091`) | The service has no published port; only the host reaches it. |
| `ConnectionStrings:Db` | unset | Optional until designs are stored; without it the health report says `not configured`. |

`global.json` names the .NET SDK. Dependabot installs the one it asks for; without it, it cannot read
projects that target a newer .NET than its own, and closes their updates as "no longer a dependency".

## Commands

```bash
dotnet test server/Twistforge.sln
```

```bash
dotnet run --project server/Api.Host --launch-profile http
```

That serves `http://localhost:5180` with whatever the last `pnpm build` put into `wwwroot`
(gitignored). For working on the UI, use the Vite dev server instead (`ui/README.md`), which
proxies `/api` to this host. The build is at zero warnings, with XML doc comments required on public
members.
