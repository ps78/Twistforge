using Npgsql;
using Twistforge.Api.Host;
using Twistforge.Api.Host.Health;
using Twistforge.Api.Host.Solver;

var builder = WebApplication.CreateBuilder(args);

builder.Services.AddProblemDetails();
builder.Services.AddSolverClient();

// The database is optional until designs are stored: without a connection string the host runs
// and its health report says "not configured".
if (builder.Configuration.GetConnectionString("Db") is { Length: > 0 } connectionString)
{
    builder.Services.AddSingleton(_ => NpgsqlDataSource.Create(connectionString));
}

var app = builder.Build();

app.UseCrossOriginIsolation();
app.UseDefaultFiles();
app.UseStaticFiles();

app.MapHealthEndpoints();
app.MapSolveEndpoints();

// An unknown /api path is a 404, never the PWA shell: a typo in a fetch must not "succeed" with HTML.
app.MapFallback("/api/{**rest}", () => Results.NotFound());
// Every other path is the PWA, which routes on the client.
app.MapFallbackToFile("index.html");

await app.RunAsync();

/// <summary>The host's entry point. Public so the tests can start it in memory.</summary>
public partial class Program;
