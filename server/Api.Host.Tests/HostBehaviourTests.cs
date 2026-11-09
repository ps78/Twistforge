using System.Net;

namespace Twistforge.Api.Host.Tests;

/// <summary>
/// What every response of the host does, whatever the path: cross-origin isolation, and a 404
/// rather than the app shell for an unknown <c>/api</c> path.
/// </summary>
public sealed class HostBehaviourTests : IDisposable
{
    /// <summary>A fresh host per test, so no test sees another's fake solver.</summary>
    private readonly HostFactory factory = new();

    /// <summary>Stops the in-memory host.</summary>
    public void Dispose() => factory.Dispose();

    [Theory]
    [InlineData("/api/health")]
    [InlineData("/api/nothing-here")]
    [InlineData("/some/client/route")]
    public async Task Every_response_is_cross_origin_isolated(string path)
    {
        using var client = factory.CreateClient();
        using var response = await client.GetAsync(new Uri(path, UriKind.Relative));

        Assert.Equal("same-origin", response.Headers.GetValues("Cross-Origin-Opener-Policy").Single());
        Assert.Equal("require-corp", response.Headers.GetValues("Cross-Origin-Embedder-Policy").Single());
    }

    [Fact]
    public async Task An_unknown_api_path_is_not_found_rather_than_the_app_shell()
    {
        using var client = factory.CreateClient();
        using var response = await client.GetAsync(new Uri("/api/nothing-here", UriKind.Relative));

        Assert.Equal(HttpStatusCode.NotFound, response.StatusCode);
    }
}
