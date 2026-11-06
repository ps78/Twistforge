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
    public FakeSolver Solver { get; } = new();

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
    public List<(HttpMethod Method, string Path, string? Body)> Received { get; } = [];

    /// <summary>The answer to every request. Throw <see cref="HttpRequestException"/> to play "down".</summary>
    public Func<HttpRequestMessage, HttpResponseMessage> Respond { get; set; } =
        _ => new HttpResponseMessage(HttpStatusCode.NotFound);

    protected override async Task<HttpResponseMessage> SendAsync(HttpRequestMessage request, CancellationToken cancellationToken)
    {
        var body = request.Content is null ? null : await request.Content.ReadAsStringAsync(cancellationToken);
        Received.Add((request.Method, request.RequestUri!.AbsolutePath, body));
        return Respond(request);
    }
}
