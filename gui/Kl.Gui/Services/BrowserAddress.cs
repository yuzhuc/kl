namespace Kl.Gui.Services;

public enum BrowserTargetKind
{
    Url,
    File,
    Search
}

public readonly record struct BrowserTarget(BrowserTargetKind Kind, Uri Uri);

/// <summary>Turns address-bar text into a URL, a local file, or a web search.</summary>
public static class BrowserAddress
{
    public const string SearchPrefix = "https://cn.bing.com/search?q=";

    public static BrowserTarget? Parse(string? input, string? workspacePath)
    {
        var text = input?.Trim();
        if (string.IsNullOrEmpty(text))
        {
            return null;
        }

        if (Uri.TryCreate(text, UriKind.Absolute, out var absolute)
            && (absolute.Scheme == Uri.UriSchemeHttp
                || absolute.Scheme == Uri.UriSchemeHttps
                || absolute.Scheme == Uri.UriSchemeFile))
        {
            return new BrowserTarget(
                absolute.Scheme == Uri.UriSchemeFile ? BrowserTargetKind.File : BrowserTargetKind.Url,
                absolute);
        }

        // Multi-word input is a search; probing the file system on every keystroke
        // would make the address suggestions wait on slow/network workspaces.
        if (!text.Any(char.IsWhiteSpace)
            && ResolveExistingPath(text, workspacePath) is { } existing)
        {
            return new BrowserTarget(BrowserTargetKind.File, new Uri(existing));
        }

        if (LooksLikeLocalPath(text))
        {
            return new BrowserTarget(BrowserTargetKind.File, new Uri(Path.GetFullPath(text)));
        }

        if (LooksLikeHost(text) && Uri.TryCreate(BuildHostUrl(text), UriKind.Absolute, out var host))
        {
            return new BrowserTarget(BrowserTargetKind.Url, host);
        }

        return new BrowserTarget(
            BrowserTargetKind.Search,
            new Uri(SearchPrefix + Uri.EscapeDataString(text)));
    }

    private static string? ResolveExistingPath(string text, string? workspacePath)
    {
        try
        {
            var candidate = Path.IsPathRooted(text)
                ? text
                : workspacePath is null ? null : Path.Combine(workspacePath, text);
            if (candidate is null)
            {
                return null;
            }

            var full = Path.GetFullPath(candidate);
            return File.Exists(full) || Directory.Exists(full) ? full : null;
        }
        catch (Exception)
        {
            return null;
        }
    }

    private static bool LooksLikeLocalPath(string text) =>
        text.StartsWith('/')
        || text.StartsWith(@"\\", StringComparison.Ordinal)
        || text.StartsWith(@".\", StringComparison.Ordinal)
        || text.StartsWith("~/", StringComparison.Ordinal)
        || text.Length >= 3 && char.IsLetter(text[0]) && text[1] == ':' && text[2] is '\\' or '/';

    private static bool LooksLikeHost(string text)
    {
        if (text.Any(char.IsWhiteSpace) || text.Contains('/') || text.Contains('\\'))
        {
            return false;
        }

        var host = text.Split(':')[0];
        return host.Equals("localhost", StringComparison.OrdinalIgnoreCase)
            || host.Equals("127.0.0.1", StringComparison.Ordinal)
            || host.StartsWith("www.", StringComparison.OrdinalIgnoreCase)
            || host.Contains('.');
    }

    private static string BuildHostUrl(string text)
    {
        var local = text.StartsWith("localhost", StringComparison.OrdinalIgnoreCase)
            || text.StartsWith("127.0.0.1", StringComparison.Ordinal);
        return $"{(local ? "http" : "https")}://{text}";
    }
}
