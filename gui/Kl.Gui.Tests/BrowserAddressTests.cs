using Kl.Gui.Services;
using Xunit;

namespace Kl.Gui.Tests;

public sealed class BrowserAddressTests
{
    [Theory]
    [InlineData("https://example.com/docs")]
    [InlineData("http://example.com")]
    public void KeepsAbsoluteHttpUrls(string input)
    {
        var target = BrowserAddress.Parse(input, null);

        Assert.NotNull(target);
        Assert.Equal(BrowserTargetKind.Url, target!.Value.Kind);
        Assert.Equal(input, target.Value.Uri.AbsoluteUri.TrimEnd('/'));
    }

    [Fact]
    public void AddsHttpsToDottedHost()
    {
        var target = BrowserAddress.Parse("example.com", null);

        Assert.Equal(BrowserTargetKind.Url, target!.Value.Kind);
        Assert.Equal("https://example.com/", target.Value.Uri.AbsoluteUri);
    }

    [Fact]
    public void UsesHttpForLocalhost()
    {
        var target = BrowserAddress.Parse("localhost:3000", null);

        Assert.Equal(BrowserTargetKind.Url, target!.Value.Kind);
        Assert.Equal("http://localhost:3000/", target.Value.Uri.AbsoluteUri);
    }

    [Fact]
    public void SendsPlainTextToBing()
    {
        var target = BrowserAddress.Parse("dotnet avalonia 终端", null);

        Assert.Equal(BrowserTargetKind.Search, target!.Value.Kind);
        Assert.StartsWith(BrowserAddress.SearchPrefix, target.Value.Uri.AbsoluteUri);
        Assert.Contains("dotnet%20avalonia%20", target.Value.Uri.AbsoluteUri);
    }

    [Theory]
    [InlineData("")]
    [InlineData("   ")]
    public void EmptyInputDoesNothing(string input) => Assert.Null(BrowserAddress.Parse(input, null));

    [Fact]
    public void OpensExistingRelativeFileInWorkspace()
    {
        using var temp = new TempDirectory();
        var directory = Path.Combine(temp.Path, "src");
        Directory.CreateDirectory(directory);
        var file = Path.Combine(directory, "main.cs");
        File.WriteAllText(file, "internal class Program { }");

        var target = BrowserAddress.Parse("src/main.cs", temp.Path);

        Assert.Equal(BrowserTargetKind.File, target!.Value.Kind);
        Assert.Equal(file, target.Value.Uri.LocalPath);
    }

    [Fact]
    public void OpensExistingDirectory()
    {
        using var temp = new TempDirectory();
        var directory = Path.Combine(temp.Path, "docs");
        Directory.CreateDirectory(directory);

        var target = BrowserAddress.Parse(directory, null);

        Assert.Equal(BrowserTargetKind.File, target!.Value.Kind);
        Assert.Equal(directory, target.Value.Uri.LocalPath.TrimEnd(Path.DirectorySeparatorChar));
    }

    [Fact]
    public void OpensExplicitFileUri()
    {
        var target = BrowserAddress.Parse("file:///C:/Windows/win.ini", null);

        Assert.Equal(BrowserTargetKind.File, target!.Value.Kind);
        Assert.Equal("file", target.Value.Uri.Scheme);
    }

    [Fact]
    public void TreatsOtherSchemesAsSearch()
    {
        var target = BrowserAddress.Parse("mailto:someone@example.com", null);

        Assert.Equal(BrowserTargetKind.Search, target!.Value.Kind);
    }

    [Fact]
    public void TreatsDottedWordAsHost()
    {
        var target = BrowserAddress.Parse("node.js", null);

        Assert.Equal(BrowserTargetKind.Url, target!.Value.Kind);
        Assert.Equal("https://node.js/", target.Value.Uri.AbsoluteUri);
    }
}
