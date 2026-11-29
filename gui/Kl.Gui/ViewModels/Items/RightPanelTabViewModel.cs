namespace Kl.Gui.ViewModels;

public enum RightPanelTabKind
{
    Browser,
    Terminal
}

/// <summary>One tab in the Codex-style right panel.</summary>
public abstract class RightPanelTabViewModel : ObservableObject
{
    private bool _isActive;

    public abstract RightPanelTabKind Kind { get; }

    public abstract string Title { get; }

    public bool IsBrowser => Kind == RightPanelTabKind.Browser;

    public bool IsTerminal => Kind == RightPanelTabKind.Terminal;

    public bool IsActive
    {
        get => _isActive;
        set => SetProperty(ref _isActive, value);
    }

    public abstract override void RefreshLocalization();
}
