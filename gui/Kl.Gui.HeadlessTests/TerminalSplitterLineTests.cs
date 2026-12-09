using Avalonia.Controls;
using Avalonia.Media;
using Avalonia.Threading;
using Kl.Gui.Tests;

namespace Kl.Gui.HeadlessTests;

[Collection("avalonia")]
public sealed class TerminalSplitterLineTests
{
    private readonly AvaloniaFixture _avalonia;

    public TerminalSplitterLineTests(AvaloniaFixture avalonia)
    {
        _avalonia = avalonia;
    }

    [Theory]
    [InlineData("right")]
    [InlineData("bottom")]
    public void SplitterLineHidesWhilePanelClosed(string position) => _avalonia.Run(() =>
    {
        using var temp = new TempDirectory();
        var store = temp.CreateStore();
        TestData.Seed(store, temp.Path);
        var vm = TestData.CreateViewModel(temp, store, new FakeCoreSessionService());
        vm.SetReduceMotionMode("on");
        vm.SetTerminalPosition(position);
        var window = new MainWindow(vm);
        window.Show();
        Dispatcher.UIThread.RunJobs();
        var splitter = window.FindControl<Border>("TerminalSplitter")!;
        var line = window.FindControl<Border>("TerminalSplitterLine")!;
        var panel = window.FindControl<Border>("TerminalPanelBorder")!;

        Assert.True(splitter.IsVisible);
        Assert.DoesNotContain("panel-open", splitter.Classes);
        Assert.False(line.IsVisible);
        Assert.Equal(Colors.Transparent, ((ISolidColorBrush)line.Background!).Color);
        Assert.Equal(0, position == "right" ? panel.BorderThickness.Left : panel.BorderThickness.Top);

        vm.IsTerminalPanelOpen = true;
        Dispatcher.UIThread.RunJobs();
        window.UpdateLayout();
        Dispatcher.UIThread.RunJobs();
        Assert.Contains("panel-open", splitter.Classes);
        Assert.True(line.IsVisible);
        Assert.NotEqual(Colors.Transparent, ((ISolidColorBrush)line.Background!).Color);
        Assert.Equal(1, position == "right" ? panel.BorderThickness.Left : panel.BorderThickness.Top);

        window.Close();
        Dispatcher.UIThread.RunJobs();
    });
}
