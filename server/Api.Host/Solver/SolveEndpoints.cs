using System.Net;
using Microsoft.AspNetCore.Http.Features;
using Microsoft.Extensions.Options;

namespace Twistforge.Api.Host.Solver;

/// <summary>
/// <c>/api/solve/*</c>: the browser's only way to the solver service.
/// </summary>
/// <remarks>
/// <para>
/// Each endpoint forwards one call verbatim: the same JSON, the same status, and for the event
/// stream the same server-sent events, copied as they arrive rather than buffered. The host does
/// not parse the engine's JSON, so the wire format is defined once, by the engine.
/// </para>
/// <para>
/// These are thin endpoints rather than a generic reverse-proxy route so that auth and per-user
/// rate limits have an obvious place to go once the app is public. Which of the two to keep is
/// still open (design.md, open decision 1).
/// </para>
/// </remarks>
public static partial class SolveEndpoints
{
    /// <summary>The name of the <see cref="HttpClient"/> that talks to the service.</summary>
    public const string ClientName = "solver";

    /// <summary>The largest job request accepted. Requests are small JSON; this stops abuse.</summary>
    public const long MaxRequestBytes = 1 << 20;

    /// <summary>Registers the client the endpoints forward through.</summary>
    public static IServiceCollection AddSolverClient(this IServiceCollection services)
    {
        services.AddOptions<SolverOptions>().BindConfiguration(SolverOptions.Section);
        services.AddHttpClient(ClientName, (provider, client) =>
        {
            client.BaseAddress = provider.GetRequiredService<IOptions<SolverOptions>>().Value.BaseUrl;
            // Event streams last as long as the job; the caller's disconnect is what ends them.
            client.Timeout = Timeout.InfiniteTimeSpan;
        });
        return services;
    }

    /// <summary>Maps the solve endpoints under <c>/api/solve</c>.</summary>
    public static IEndpointRouteBuilder MapSolveEndpoints(this IEndpointRouteBuilder app)
    {
        var solve = app.MapGroup("/api/solve");

        solve.MapPost("/", async (HttpContext context, IHttpClientFactory clients) =>
        {
            // Read the request first, so that a request too large is a 413 here rather than a
            // failed upload that would look like an unreachable service.
            if (context.Request.ContentLength > MaxRequestBytes)
            {
                return Results.StatusCode(StatusCodes.Status413PayloadTooLarge);
            }
            using var body = new MemoryStream();
            await context.Request.Body.CopyToAsync(body, context.RequestAborted);
            if (body.Length > MaxRequestBytes)
            {
                return Results.StatusCode(StatusCodes.Status413PayloadTooLarge);
            }

            using var upstream = new HttpRequestMessage(HttpMethod.Post, "solve")
            {
                Content = new ByteArrayContent(body.ToArray()),
            };
            upstream.Content.Headers.ContentType = new("application/json");
            await Forward(context, clients, upstream);
            return Results.Empty;
        });

        solve.MapGet("/jobs/{id:guid}/events", async (Guid id, HttpContext context, IHttpClientFactory clients) =>
        {
            using var upstream = new HttpRequestMessage(HttpMethod.Get, $"jobs/{id}/events");
            await Forward(context, clients, upstream);
        });

        solve.MapDelete("/jobs/{id:guid}", async (Guid id, HttpContext context, IHttpClientFactory clients) =>
        {
            using var upstream = new HttpRequestMessage(HttpMethod.Delete, $"jobs/{id}");
            await Forward(context, clients, upstream);
        });

        return app;
    }

    /// <summary>
    /// Sends <paramref name="upstream"/> to the service and copies the answer back as it streams.
    /// An unreachable service becomes a 502, so the browser can tell "the solver is down" from
    /// "the solver said no".
    /// </summary>
    private static async Task Forward(HttpContext context, IHttpClientFactory clients, HttpRequestMessage upstream)
    {
        var client = clients.CreateClient(ClientName);
        var aborted = context.RequestAborted;
        HttpResponseMessage response;
        try
        {
            response = await client.SendAsync(upstream, HttpCompletionOption.ResponseHeadersRead, aborted);
        }
        catch (HttpRequestException error)
        {
            LogUnreachable(
                context.RequestServices.GetRequiredService<ILoggerFactory>().CreateLogger(typeof(SolveEndpoints)),
                error,
                client.BaseAddress);
            await Results.Problem(
                title: "The solver service is unreachable.",
                statusCode: (int)HttpStatusCode.BadGateway).ExecuteAsync(context);
            return;
        }

        using (response)
        {
            context.Response.StatusCode = (int)response.StatusCode;
            if (response.Content.Headers.ContentType is { } type)
            {
                context.Response.ContentType = type.ToString();
            }
            if (response.Headers.CacheControl is { } cache)
            {
                context.Response.Headers.CacheControl = cache.ToString();
            }
            // Server-sent events must reach the browser one by one, not when a buffer fills.
            context.Features.Get<IHttpResponseBodyFeature>()?.DisableBuffering();

            await using var body = await response.Content.ReadAsStreamAsync(aborted);
            var buffer = new byte[16 * 1024];
            try
            {
                int read;
                while ((read = await body.ReadAsync(buffer, aborted)) > 0)
                {
                    await context.Response.Body.WriteAsync(buffer.AsMemory(0, read), aborted);
                    await context.Response.Body.FlushAsync(aborted);
                }
            }
            catch (OperationCanceledException) when (aborted.IsCancellationRequested)
            {
                // The browser went away. The job itself keeps running; only DELETE stops it.
            }
        }
    }

    /// <summary>Logs that the service could not be reached, and at which address, for whoever runs the host.</summary>
    [LoggerMessage(Level = LogLevel.Warning, Message = "Solver service unreachable at {BaseUrl}")]
    private static partial void LogUnreachable(ILogger logger, Exception error, Uri? baseUrl);
}
