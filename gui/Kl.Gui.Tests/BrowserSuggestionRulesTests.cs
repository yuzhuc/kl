using Kl.Gui.Services;
using Xunit;

namespace Kl.Gui.Tests;

public sealed class BrowserSuggestionRulesTests
{
    [Fact]
    public void EmptyInputReturnsNothing()
    {
        Assert.Empty(BrowserSuggestionRules.Build("  ", Array.Empty<BrowserRecentPage>(), null));
    }

    [Fact]
    public void BuildsActionRowForPlainText()
    {
        var suggestions = BrowserSuggestionRules.Build(
            "dotnet avalonia",
            Array.Empty<BrowserRecentPage>(),
            null);

        var suggestion = Assert.Single(suggestions);
        Assert.Equal(BrowserSuggestionKind.Search, suggestion.Kind);
        Assert.Equal("dotnet avalonia", suggestion.Text);
        Assert.StartsWith(BrowserAddress.SearchPrefix, suggestion.Uri.AbsoluteUri);
    }

    [Fact]
    public void ActionRowComesBeforeMatchingRecents()
    {
        var recent = new BrowserRecentPage(
            "https://example.com/docs",
            "Example Docs",
            new Uri("https://example.com/docs"));

        var suggestions = BrowserSuggestionRules.Build("example", [recent], null);

        Assert.Equal(2, suggestions.Count);
        Assert.Equal(BrowserSuggestionKind.Search, suggestions[0].Kind);
        Assert.Equal(BrowserSuggestionKind.Recent, suggestions[1].Kind);
        Assert.Equal("Example Docs", suggestions[1].Label);
    }

    [Fact]
    public void SkipsRecentThatMatchesTheActionUri()
    {
        var recent = new BrowserRecentPage(
            "https://example.com/",
            "Example",
            new Uri("https://example.com/"));

        var suggestions = BrowserSuggestionRules.Build("example.com", [recent], null);

        var suggestion = Assert.Single(suggestions);
        Assert.Equal(BrowserSuggestionKind.Open, suggestion.Kind);
        Assert.Equal("https://example.com/", suggestion.Uri.AbsoluteUri);
    }

    [Fact]
    public void CapsRecentsAtTheLimit()
    {
        var recents = Enumerable.Range(0, 10)
            .Select(index => new BrowserRecentPage(
                $"https://site{index}.test/page",
                $"Match {index}",
                new Uri($"https://site{index}.test/page")))
            .ToArray();

        var suggestions = BrowserSuggestionRules.Build("Match", recents, null, limit: 3);

        Assert.Equal(3, suggestions.Count);
        Assert.Equal(
            new[] { BrowserSuggestionKind.Search, BrowserSuggestionKind.Recent, BrowserSuggestionKind.Recent },
            suggestions.Select(item => item.Kind));
        Assert.Equal("Match 0", suggestions[1].Label);
        Assert.Equal("Match 1", suggestions[2].Label);
    }

    [Fact]
    public void OpensExistingWorkspaceFile()
    {
        using var temp = new TempDirectory();
        var file = Path.Combine(temp.Path, "notes.txt");
        File.WriteAllText(file, "hello");

        var suggestions = BrowserSuggestionRules.Build("notes.txt", [], temp.Path);

        var suggestion = Assert.Single(suggestions);
        Assert.Equal(BrowserSuggestionKind.Open, suggestion.Kind);
        Assert.Equal(file, suggestion.Uri.LocalPath);
        Assert.Equal("notes.txt", suggestion.Text);
    }
}

public sealed class BrowserRecentsTests : IDisposable
{
    public BrowserRecentsTests() => BrowserRecents.Clear();

    public void Dispose() => BrowserRecents.Clear();

    [Fact]
    public void RemembersHttpPagesOnly()
    {
        BrowserRecents.Remember("file:///C:/notes.txt", "Notes");
        BrowserRecents.Remember("ftp://example.com/file", "Ftp");
        BrowserRecents.Remember("https://example.com/docs", "Docs");

        var page = Assert.Single(BrowserRecents.Snapshot());
        Assert.Equal("https://example.com/docs", page.Url);
        Assert.Equal("Docs", page.Title);
    }

    [Fact]
    public void DedupesAndMovesThePageToTheFront()
    {
        BrowserRecents.Remember("https://a.test/", "A");
        BrowserRecents.Remember("https://b.test/", "B");
        BrowserRecents.Remember("https://a.test/", "A again");

        var pages = BrowserRecents.Snapshot();
        Assert.Equal(2, pages.Count);
        Assert.Equal("https://a.test/", pages[0].Url);
        Assert.Equal("A again", pages[0].Title);
    }

    [Fact]
    public void KeepsTheExistingTitleWhenTheNewOneIsMissing()
    {
        BrowserRecents.Remember("https://a.test/", "A");
        BrowserRecents.Remember("https://a.test/", null);

        var page = Assert.Single(BrowserRecents.Snapshot());
        Assert.Equal("A", page.Title);
    }

    [Fact]
    public void CapsAtTwentyEntries()
    {
        for (var index = 0; index < 25; index++)
        {
            BrowserRecents.Remember($"https://site{index}.test/", $"Site {index}");
        }

        var pages = BrowserRecents.Snapshot();
        Assert.Equal(20, pages.Count);
        Assert.Equal("https://site24.test/", pages[0].Url);
    }

    [Fact]
    public void ClearDropsEverything()
    {
        BrowserRecents.Remember("https://example.com/", "Example");

        BrowserRecents.Clear();

        Assert.Empty(BrowserRecents.Snapshot());
    }
}
