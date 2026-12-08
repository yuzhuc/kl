using Kl.Gui.ViewModels;
 
namespace Kl.Gui.Tests;
 
public sealed class ChatItemTurnLabelTests
{
    [Fact]
    public void DividerShowsOnlyOnDayChange()
    {
        var noon = DateTimeOffset.Now.Date.AddHours(12);
        var first = ChatItemViewModel.User("hey", timestamp: noon);
        Assert.True(first.ShowTurnLabel);
        Assert.True(ChatItemViewModel.IsNewTurnDay(null, first));
 
        var sameDay = ChatItemViewModel.User("again", timestamp: noon.AddHours(2));
        Assert.False(ChatItemViewModel.IsNewTurnDay(first, sameDay));
 
        var nextDay = ChatItemViewModel.User("tomorrow", timestamp: noon.AddDays(1));
        Assert.True(ChatItemViewModel.IsNewTurnDay(sameDay, nextDay));
    }

    [Fact]
    public void TurnLabelTodayShowsJinTian()
    {
        var now = DateTimeOffset.Now;
        var item = ChatItemViewModel.User("hey", timestamp: now);
        Assert.Equal("今天 " + now.ToLocalTime().ToString("H:mm"), item.TurnLabel);
    }

    [Fact]
    public void TurnLabelOldShowsFullDate()
    {
        var old = new DateTimeOffset(2026, 10, 19, 14, 7, 0, TimeSpan.FromHours(8));
        var item = ChatItemViewModel.User("hey", timestamp: old);
        Assert.Equal("10月19日周一 14:07", item.TurnLabel);
    }

    [Fact]
    public void TimestampTodayIsBareTime()
    {
        var now = DateTimeOffset.Now;
        var item = ChatItemViewModel.User("hey", timestamp: now);
        Assert.Equal(now.ToLocalTime().ToString("H:mm"), item.TimestampLabel);
    }

    [Fact]
    public void TimestampOldShowsDateAndTime()
    {
        var old = new DateTimeOffset(2026, 10, 19, 14, 7, 0, TimeSpan.FromHours(8));
        var item = ChatItemViewModel.User("hey", timestamp: old);
        Assert.Equal("10月19日 14:07", item.TimestampLabel);
    }

    [Fact]
    public void LatestAssistantFlagFollowsLastAssistant()
    {
        using var temp = new TempDirectory();
        var store = temp.CreateStore();
        TestData.Seed(store, temp.Path);
        var vm = TestData.CreateViewModel(temp, store, new FakeCoreSessionService());

        var first = ChatItemViewModel.Assistant("one");
        first.Complete();
        var second = ChatItemViewModel.Assistant("two");
        second.Complete();
        vm.Messages.Add(first);
        vm.Messages.Add(second);

        Assert.False(first.IsLatestAssistant);
        Assert.True(second.IsLatestAssistant);
    }
}
