using Loc = Kl.Gui.Services.Localization;

namespace Kl.Gui.ViewModels;

/// <summary>One terminal tab; the process itself lives in the view.</summary>
public sealed class TerminalTabViewModel : RightPanelTabViewModel
{
    private string _shell;

    public TerminalTabViewModel(int number, string shell)
    {
        Number = number;
        _shell = shell;
    }

    public override RightPanelTabKind Kind => RightPanelTabKind.Terminal;

    public int Number { get; }

    public override string Title => $"{Loc.T("终端")} {Number}";

    public string Shell
    {
        get => _shell;
        set
        {
            if (SetProperty(ref _shell, value))
            {
                OnPropertyChanged(nameof(ShellDisplayName));
            }
        }
    }

    public string ShellDisplayName => Shell switch
    {
        "cmd" => Loc.T("命令提示符"),
        "git-bash" => "Git Bash",
        _ => "PowerShell"
    };

    public override void RefreshLocalization()
    {
        OnPropertyChanged(nameof(Title));
        OnPropertyChanged(nameof(ShellDisplayName));
    }
}
