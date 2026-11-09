using System.Net;
using Microsoft.AspNetCore.Hosting;
using Microsoft.AspNetCore.Mvc.Testing;
using Microsoft.Extensions.DependencyInjection;
using Twistforge.Api.Host.Solver;

namespace Twistforge.Api.Host.Tests;

/// <summary>
/// The host in memory, with the solver service replaced by <see cref="FakeSolver"/>.
/// </summary>
public sealed class HostFactory : WebApplicationFactory<Program>
{
    /// <summary>The fake service every request to the solver goes to; tests set its answer.</summary>
    public FakeSolver Solver { get; } = new();

    /// <summary>
    /// Points the solver client at a made-up address and routes it through <see cref="Solver"/>, so
    /// no test needs a running service.
    /// </summary>
    protected override void ConfigureWebHost(IWebHostBuilder builder)
    {
        builder.UseSetting("Solver:BaseUrl", "http://solver.test/");
        builder.ConfigureServices(services =>
            services.AddHttpClient(SolveEndpoints.ClientName).ConfigurePrimaryHttpMessageHandler(() => Solver));
    }
}

/// <summary>
/// Stands in for the solver service: records what the host sent and answers with <see cref="Respond"/>.
/// </summary>
public sealed class FakeSolver : HttpMessageHandler
{
    /// <summary>Every request the host sent, in order: its method, path and body.</summary>
    public List<(HttpMethod Method, string Path, string? Body)> Received { get; } = [];

    /// <summary>The answer to every request. Throw <see cref="HttpRequestException"/> to play "down".</summary>
    public Func<HttpRequestMessage, HttpResponseMessage> Respond { get; set; } =
        _ => new HttpResponseMessage(HttpStatusCode.NotFound);

    /// <summary>Records the request, body included, and answers with <see cref="Respond"/>.</summary>
    protected override async Task<HttpResponseMessage> SendAsync(HttpRequestMessage request, CancellationToken cancellationToken)
    {
        var body = request.Content is null ? null : await request.Content.ReadAsStringAsync(cancellationToken);
        Received.Add((request.Method, request.RequestUri!.AbsolutePath, body));
        return Respond(request);
    }
}
