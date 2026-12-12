using Avalonia;
using Avalonia.Controls;
using Avalonia.Layout;
using Avalonia.LogicalTree;
using Avalonia.Media;
using Avalonia.Threading;
using Kl.Gui.Tests;
using Kl.Gui.ViewModels;

namespace Kl.Gui.HeadlessTests;

[Collection("avalonia")]
public sealed class ChatCodexParityTests
{
    private readonly AvaloniaFixture _avalonia;

    public ChatCodexParityTests(AvaloniaFixture avalonia)
    {
        _avalonia = avalonia;
    }

    [Fact]
    public void UserMessageHasCodexBubble() => _avalonia.Run(() =>
    {
        using var temp = new TempDirectory();
        var store = temp.CreateStore();
        TestData.Seed(store, temp.Path);
        var vm = TestData.CreateViewModel(temp, store, new FakeCoreSessionService());
        vm.Messages.Add(ChatItemViewModel.User("question"));
        var window = new MainWindow(vm);
        window.Show();
        Dispatcher.UIThread.RunJobs();

        var panel = window.GetLogicalDescendants().OfType<StackPanel>()
            .First(p => p.Classes.Contains("chat-user"));
        Assert.Equal(HorizontalAlignment.Right, panel.HorizontalAlignment);

        var bubble = window.GetLogicalDescendants().OfType<Border>()
            .First(b => b.Classes.Contains("chat-user-bubble"));
        var bg = Assert.IsAssignableFrom<ISolidColorBrush>(bubble.Background);
        Assert.Equal(255, bg.Color.A);
        Assert.Equal(new Thickness(15, 10, 15, 10), bubble.Padding);
        Assert.Equal(HorizontalAlignment.Right, bubble.HorizontalAlignment);
        Assert.Equal(new CornerRadius(16), bubble.CornerRadius);
        Assert.Equal(560, bubble.MaxWidth);

        var actions = window.GetLogicalDescendants().OfType<StackPanel>()
            .First(p => p.Classes.Contains("chat-user-actions"));
        Assert.Equal(HorizontalAlignment.Right, actions.HorizontalAlignment);

        window.Close();
        Dispatcher.UIThread.RunJobs();
    });

    [Fact]
    public void ChatBodyIsFourteenOverTwentyTwo() => _avalonia.Run(() =>
    {
        using var temp = new TempDirectory();
        var store = temp.CreateStore();
        TestData.Seed(store, temp.Path);
        var vm = TestData.CreateViewModel(temp, store, new FakeCoreSessionService());
        vm.Messages.Add(ChatItemViewModel.User("question"));
        var window = new MainWindow(vm);
        window.Show();
        Dispatcher.UIThread.RunJobs();

        var text = window.GetLogicalDescendants().OfType<SelectableTextBlock>().First();
        Assert.Equal(14, text.FontSize);
        Assert.Equal(22, text.LineHeight);

        window.Close();
        Dispatcher.UIThread.RunJobs();
    });

    [Fact]
    public void EffortBrushIsCodexGray() => _avalonia.Run(() =>
    {
        using var temp = new TempDirectory();
        var store = temp.CreateStore();
        TestData.Seed(store, temp.Path);
        var vm = TestData.CreateViewModel(temp, store, new FakeCoreSessionService());
        var brush = Assert.IsType<SolidColorBrush>(vm.ReasoningEffortBrush);
        Assert.Equal(Color.Parse("#7C7D81"), brush.Color);
    });
}