using Loc = Kl.Gui.Services.Localization;

namespace Kl.Gui.Services;

public enum BrowserSuggestionKind
{
    Search,
    Open,
    Recent
}

public sealed record BrowserSuggestion(
    BrowserSuggestionKind Kind,
    string Label,
    string Detail,
    Uri Uri,
    string Text);

public sealed record BrowserRecentPage(string Url, string? Title, Uri Uri);

/// <summary>Local, network-free address-bar suggestions: one action row plus recents.</summary>
public static class BrowserSuggestionRules
{
    public static IReadOnlyList<BrowserSuggestion> Build(
        string? input,
        IReadOnlyList<BrowserRecentPage> recents,
        string? workspacePath,
        int limit = 7)
    {
        var text = input?.Trim() ?? string.Empty;
        if (text.Length == 0 || limit <= 0)
        {
            return Array.Empty<BrowserSuggestion>();
        }

        if (BrowserAddress.Parse(text, workspacePath) is not { } target)
        {
            return Array.Empty<BrowserSuggestion>();
        }

        var suggestions = new List<BrowserSuggestion>
        {
            target.Kind == BrowserTargetKind.Search
                ? new BrowserSuggestion(
                    BrowserSuggestionKind.Search,
                    Loc.F("搜索“{0}”", text),
                    target.Uri.Host,
                    target.Uri,
                    text)
                : new BrowserSuggestion(
                    BrowserSuggestionKind.Open,
                    Loc.F("打开 {0}", Display(target)),
                    target.Uri.Host,
                    target.Uri,
                    text)
        };

        foreach (var page in recents)
        {
            if (suggestions.Count >= limit)
            {
                break;
            }

            if (suggestions.Any(item => item.Uri == page.Uri))
            {
                continue;
            }

            var titleMatches = page.Title?.Contains(text, StringComparison.CurrentCultureIgnoreCase) == true;
            var urlMatches = page.Url.Contains(text, StringComparison.CurrentCultureIgnoreCase);
            if (!titleMatches && !urlMatches)
            {
                continue;
            }

            suggestions.Add(new BrowserSuggestion(
                BrowserSuggestionKind.Recent,
                string.IsNullOrWhiteSpace(page.Title) ? page.Url : page.Title!,
                page.Uri.Host,
                page.Uri,
                page.Url));
        }

        return suggestions;
    }

    private static string Display(BrowserTarget target) =>
        target.Kind == BrowserTargetKind.File ? target.Uri.LocalPath : target.Uri.AbsoluteUri;
}

/// <summary>In-memory recent pages shared by all right-panel browser tabs.</summary>
public static class BrowserRecents
{
    private const int MaxEntries = 20;
    private static readonly object Lock = new();
    private static readonly List<BrowserRecentPage> Entries = [];

    public static void Remember(string? url, string? title)
    {
        if (!Uri.TryCreate(url, UriKind.Absolute, out var uri)
            || (uri.Scheme != Uri.UriSchemeHttp && uri.Scheme != Uri.UriSchemeHttps))
        {
            return;
        }

        lock (Lock)
        {
            var existing = Entries.FirstOrDefault(
                item => string.Equals(item.Url, uri.AbsoluteUri, StringComparison.OrdinalIgnoreCase));
            var finalTitle = string.IsNullOrWhiteSpace(title) ? existing?.Title : title;
            Entries.RemoveAll(
                item => string.Equals(item.Url, uri.AbsoluteUri, StringComparison.OrdinalIgnoreCase));
            Entries.Insert(0, new BrowserRecentPage(uri.AbsoluteUri, finalTitle, uri));
            if (Entries.Count > MaxEntries)
            {
                Entries.RemoveRange(MaxEntries, Entries.Count - MaxEntries);
            }
        }
    }

    public static IReadOnlyList<BrowserRecentPage> Snapshot()
    {
        lock (Lock)
        {
            return Entries.ToList();
        }
    }

    public static void Clear()
    {
        lock (Lock)
        {
            Entries.Clear();
        }
    }
}
