namespace Twistforge.Api.Host;

/// <summary>
/// Sends the two headers that make the page cross-origin isolated.
/// </summary>
/// <remarks>
/// Isolation is what unlocks <c>SharedArrayBuffer</c>, and with it threads in the WebAssembly
/// engine. The price is that the page may load nothing cross-origin that does not opt in, which
/// suits an app that loads nothing cross-origin at all. Sent on every response, the PWA shell
/// included, because isolation is decided by the top-level document.
/// </remarks>
public static class CrossOriginIsolation
{
    /// <summary>Adds <c>Cross-Origin-Opener-Policy</c> and <c>Cross-Origin-Embedder-Policy</c> to every response.</summary>
    public static IApplicationBuilder UseCrossOriginIsolation(this IApplicationBuilder app) =>
        app.Use((context, next) =>
        {
            context.Response.Headers["Cross-Origin-Opener-Policy"] = "same-origin";
            context.Response.Headers["Cross-Origin-Embedder-Policy"] = "require-corp";
            return next(context);
        });
}
