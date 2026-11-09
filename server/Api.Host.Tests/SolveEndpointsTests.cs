using System.Net;
using System.Net.Http.Json;
using System.Text;
using System.Text.Json;

namespace Twistforge.Api.Host.Tests;

/// <summary>
/// The <c>/api/solve</c> endpoints and <c>/api/health</c> against a fake solver service: that
/// calls are forwarded verbatim, streams pass through, and failures are reported as such.
/// </summary>
public sealed class SolveEndpointsTests : IDisposable
{
    /// <summary>A fresh host per test, so no test sees another's fake solver.</summary>
    private readonly HostFactory factory = new();

    /// <summary>Stops the in-memory host.</summary>
    public void Dispose() => factory.Dispose();

    /// <summary>A response from the fake service with a JSON body.</summary>
    private static HttpResponseMessage Json(HttpStatusCode status, string json) =>
        new(status) { Content = new StringContent(json, Encoding.UTF8, "application/json") };

    [Fact]
    public async Task Post_forwards_the_request_verbatim_and_returns_the_service_answer()
    {
        factory.Solver.Respond = _ => Json(HttpStatusCode.Accepted, """{"jobId":"0b9f6f2e-0000-4000-8000-000000000000"}""");
        var request = """{"kind":"enumerate","generators":[[1,0]]}""";

        using var client = factory.CreateClient();
        using var response = await client.PostAsync(
            new Uri("/api/solve", UriKind.Relative),
            new StringContent(request, Encoding.UTF8, "application/json"));

        Assert.Equal(HttpStatusCode.Accepted, response.StatusCode);
        Assert.Contains("0b9f6f2e", await response.Content.ReadAsStringAsync(), StringComparison.Ordinal);
        var (method, path, body) = Assert.Single(factory.Solver.Received);
        Assert.Equal((HttpMethod.Post, "/solve", request), (method, path, body));
    }

    [Fact]
    public async Task Events_stream_through_with_their_content_type()
    {
        const string stream = "event: progress\ndata: {\"type\":\"progress\"}\n\nevent: done\ndata: {\"type\":\"done\"}\n\n";
        factory.Solver.Respond = _ => new HttpResponseMessage(HttpStatusCode.OK)
        {
            Content = new StringContent(stream, Encoding.UTF8, "text/event-stream"),
        };
        var id = Guid.NewGuid();

        using var client = factory.CreateClient();
        using var response = await client.GetAsync(new Uri($"/api/solve/jobs/{id}/events", UriKind.Relative));

        Assert.Equal("text/event-stream", response.Content.Headers.ContentType?.MediaType);
        Assert.Equal(stream, await response.Content.ReadAsStringAsync());
        Assert.Equal($"/jobs/{id}/events", Assert.Single(factory.Solver.Received).Path);
    }

    [Fact]
    public async Task Delete_forwards_and_passes_the_status_through()
    {
        factory.Solver.Respond = _ => new HttpResponseMessage(HttpStatusCode.NotFound);
        var id = Guid.NewGuid();

        using var client = factory.CreateClient();
        using var response = await client.DeleteAsync(new Uri($"/api/solve/jobs/{id}", UriKind.Relative));

        Assert.Equal(HttpStatusCode.NotFound, response.StatusCode);
        Assert.Equal((HttpMethod.Delete, $"/jobs/{id}"), (factory.Solver.Received[0].Method, factory.Solver.Received[0].Path));
    }

    [Fact]
    public async Task An_unreachable_service_is_a_bad_gateway()
    {
        factory.Solver.Respond = _ => throw new HttpRequestException("connection refused");

        using var client = factory.CreateClient();
        using var response = await client.PostAsync(
            new Uri("/api/solve", UriKind.Relative),
            new StringContent("{}", Encoding.UTF8, "application/json"));

        Assert.Equal(HttpStatusCode.BadGateway, response.StatusCode);
    }

    [Fact]
    public async Task A_request_over_the_limit_is_refused_before_the_service_sees_it()
    {
        var huge = new string(' ', (int)Solver.SolveEndpoints.MaxRequestBytes + 1);

        using var client = factory.CreateClient();
        using var response = await client.PostAsync(
            new Uri("/api/solve", UriKind.Relative),
            new StringContent(huge, Encoding.UTF8, "application/json"));

        Assert.Equal(HttpStatusCode.RequestEntityTooLarge, response.StatusCode);
        Assert.Empty(factory.Solver.Received);
    }

    [Fact]
    public async Task Health_reports_the_solver_engine_and_an_unconfigured_database()
    {
        factory.Solver.Respond = _ => Json(HttpStatusCode.OK, """{"status":"ok","engine":{"name":"twistforge-engine","version":"0.1.0"}}""");

        using var client = factory.CreateClient();
        var health = await client.GetFromJsonAsync<JsonElement>(new Uri("/api/health", UriKind.Relative));

        Assert.True(health.GetProperty("solver").GetProperty("reachable").GetBoolean());
        Assert.Equal("twistforge-engine", health.GetProperty("solver").GetProperty("engine").GetProperty("name").GetString());
        Assert.Equal("not configured", health.GetProperty("database").GetString());
    }

    [Fact]
    public async Task Health_still_answers_when_the_solver_is_down()
    {
        factory.Solver.Respond = _ => throw new HttpRequestException("connection refused");

        using var client = factory.CreateClient();
        var health = await client.GetFromJsonAsync<JsonElement>(new Uri("/api/health", UriKind.Relative));

        Assert.False(health.GetProperty("solver").GetProperty("reachable").GetBoolean());
    }
}
