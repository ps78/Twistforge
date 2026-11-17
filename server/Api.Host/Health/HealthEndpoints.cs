using System.Text.Json;
using Npgsql;
using Twistforge.Api.Host.Solver;

namespace Twistforge.Api.Host.Health;

/// <summary>
/// <c>GET /api/health</c>: whether the host is up, and whether each thing behind it answers.
/// </summary>
/// <remarks>
/// It always answers 200 when the host itself runs: it is a report for a person or the page,
/// not a liveness probe that should restart the host because the solver is down. Each dependency
/// gets a short timeout so a hung one cannot hang the report.
/// </remarks>
public static class HealthEndpoints
{
    /// <summary>How long each dependency has to answer.</summary>
    public static readonly TimeSpan ProbeTimeout = TimeSpan.FromSeconds(3);

    /// <summary>Maps <c>GET /api/health</c>.</summary>
    public static IEndpointRouteBuilder MapHealthEndpoints(this IEndpointRouteBuilder app)
    {
        app.MapGet("/api/health", async (IHttpClientFactory clients, IServiceProvider services, CancellationToken aborted) =>
        {
            var solver = ProbeSolver(clients, aborted);
            var database = ProbeDatabase(services.GetService<NpgsqlDataSource>(), aborted);
            return Results.Ok(new HealthReport("ok", await solver, await database));
        });
        return app;
    }

    /// <summary>
    /// Asks the solver service for its health within <see cref="ProbeTimeout"/>. Any failure, slow
    /// answer or unreadable body counts as unreachable rather than failing the report.
    /// </summary>
    private static async Task<SolverHealth> ProbeSolver(IHttpClientFactory clients, CancellationToken aborted)
    {
        using var timeout = CancellationTokenSource.CreateLinkedTokenSource(aborted);
        timeout.CancelAfter(ProbeTimeout);
        try
        {
            var client = clients.CreateClient(SolveEndpoints.ClientName);
            using var response = await client.GetAsync(new Uri("health", UriKind.Relative), timeout.Token);
            if (!response.IsSuccessStatusCode)
            {
                return new SolverHealth(false, null, null);
            }
            using var json = JsonDocument.Parse(await response.Content.ReadAsStringAsync(timeout.Token));
            var root = json.RootElement;
            return new SolverHealth(
                true,
                root.TryGetProperty("engine", out var engine) ? engine.Clone() : null,
                root.TryGetProperty("optimal", out var optimal) && optimal.ValueKind == JsonValueKind.String
                    ? optimal.GetString()
                    : null);
        }
        catch (Exception error) when (error is HttpRequestException or OperationCanceledException or JsonException)
        {
            return new SolverHealth(false, null, null);
        }
    }

    /// <summary>
    /// Runs <c>select 1</c> within <see cref="ProbeTimeout"/>: <c>ok</c>, <c>unreachable</c>, or
    /// <c>not configured</c> when the host has no connection string.
    /// </summary>
    private static async Task<string> ProbeDatabase(NpgsqlDataSource? database, CancellationToken aborted)
    {
        if (database is null)
        {
            return "not configured";
        }
        using var timeout = CancellationTokenSource.CreateLinkedTokenSource(aborted);
        timeout.CancelAfter(ProbeTimeout);
        try
        {
            await using var command = database.CreateCommand("select 1");
            await command.ExecuteScalarAsync(timeout.Token);
            return "ok";
        }
        catch (Exception error) when (error is NpgsqlException or OperationCanceledException or TimeoutException)
        {
            return "unreachable";
        }
    }
}

/// <summary>The body of <c>GET /api/health</c>.</summary>
/// <param name="Status">Always <c>ok</c>: the host answered.</param>
/// <param name="Solver">Whether the solver service answered, and its engine version.</param>
/// <param name="Database"><c>ok</c>, <c>unreachable</c>, or <c>not configured</c>.</param>
public sealed record HealthReport(string Status, SolverHealth Solver, string Database);

/// <summary>What the solver service said about itself.</summary>
/// <param name="Reachable">Whether it answered its health check.</param>
/// <param name="Engine">The engine's name and version as the service reported them, passed through untouched.</param>
/// <param name="Optimal">
/// Where the optimal 3×3×3 tables stand (<c>loading</c>, <c>ready</c>, <c>unavailable: …</c>), as the
/// service said; <c>null</c> from a service too old to say.
/// </param>
public sealed record SolverHealth(bool Reachable, JsonElement? Engine, string? Optimal);
