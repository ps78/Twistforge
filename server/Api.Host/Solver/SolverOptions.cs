namespace Twistforge.Api.Host.Solver;

/// <summary>
/// Where the solver service lives. Bound from the <c>Solver</c> configuration section
/// (<c>Solver__BaseUrl</c> in the container).
/// </summary>
/// <remarks>
/// The service has no published port and no auth of its own, so this address is only reachable
/// from inside the Docker network. The host is its one and only caller.
/// </remarks>
public sealed class SolverOptions
{
    /// <summary>The configuration section these options are bound from.</summary>
    public const string Section = "Solver";

    /// <summary>The service's base address, e.g. <c>http://solver:8080</c> under Compose.</summary>
    public Uri BaseUrl { get; set; } = new("http://127.0.0.1:8091");
}
