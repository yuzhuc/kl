using Kl.Gui.ViewModels;

namespace Kl.Gui.Tests;

public sealed class ChatItemDurationTests
{
    [Fact]
    public void FormatDurationMatchesCodexUnits()
    {
        Assert.Equal("45s", ChatItemViewModel.FormatDuration(TimeSpan.FromSeconds(45)));
        Assert.Equal("9m 29s", ChatItemViewModel.FormatDuration(new TimeSpan(0, 9, 29)));
        Assert.Equal("1h 6m 48s", ChatItemViewModel.FormatDuration(new TimeSpan(1, 6, 48)));
        Assert.Equal("0s", ChatItemViewModel.FormatDuration(TimeSpan.Zero));
        Assert.Equal("0s", ChatItemViewModel.FormatDuration(TimeSpan.FromSeconds(-3)));
    }

    [Fact]
    public void TurnTimingSetsLabelAndDetail()
    {
        var item = ChatItemViewModel.Assistant("answer");
        Assert.False(item.HasDuration);
        Assert.Equal(string.Empty, item.DurationLabel);
        var start = new DateTimeOffset(2026, 12, 8, 11, 52, 3, TimeSpan.FromHours(8));
        item.SetTurnTiming(start, start.AddSeconds(569), 2, 10, 5);
        Assert.True(item.HasDuration);
        Assert.EndsWith("9m 29s", item.DurationLabel);
        Assert.Equal(3, item.TurnDetailText.Split("\n").Length);
        Assert.Contains("tokens 10/5", item.TurnDetailText);
        Assert.False(item.DurationExpanded);
        item.ToggleDuration();
        Assert.True(item.DurationExpanded);
    }

    [Fact]
    public void ReversedTimingHidesStrip()
    {
        var item = ChatItemViewModel.Assistant("answer");
        var now = DateTimeOffset.Now;
        item.SetTurnTiming(now, now.AddSeconds(-1), 0, 0, 0);
        Assert.False(item.HasDuration);
    }

    [Fact]
    public void LikeTogglesInMemory()
    {
        var item = ChatItemViewModel.Assistant("answer");
        Assert.False(item.IsLiked);
        item.SetLiked(true);
        Assert.True(item.IsLiked);
        item.SetLiked(false);
        Assert.False(item.IsLiked);
    }
}