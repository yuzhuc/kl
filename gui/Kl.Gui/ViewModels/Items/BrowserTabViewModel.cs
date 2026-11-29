using Loc = Kl.Gui.Services.Localization;

namespace Kl.Gui.ViewModels;

/// <summary>One browser tab in the right panel; the page lives in BrowserTabView.</summary>
public sealed class BrowserTabViewModel : RightPanelTabViewModel
{
    private string _address = string.Empty;
    private Uri? _url;
    private bool _isHome = true;
    private bool _isLoading;
    private string? _pageTitle;

    public override RightPanelTabKind Kind => RightPanelTabKind.Browser;

    public override string Title
    {
        get
        {
            if (IsHome)
            {
                return Loc.T("新标签页");
            }

            if (!string.IsNullOrWhiteSpace(PageTitle))
            {
                return PageTitle;
            }

            if (Url is { } url)
            {
                var name = url.IsFile ? Path.GetFileName(url.LocalPath) : url.Host;
                if (!string.IsNullOrWhiteSpace(name))
                {
                    return name;
                }
            }

            return Loc.T("新标签页");
        }
    }

    public string Address
    {
        get => _address;
        set => SetProperty(ref _address, value);
    }

    public Uri? Url
    {
        get => _url;
        private set
        {
            if (SetProperty(ref _url, value))
            {
                OnPropertyChanged(nameof(Title));
            }
        }
    }

    public bool IsHome
    {
        get => _isHome;
        private set
        {
            if (SetProperty(ref _isHome, value))
            {
                OnPropertyChanged(nameof(Title));
            }
        }
    }

    public bool IsLoading
    {
        get => _isLoading;
        set => SetProperty(ref _isLoading, value);
    }

    public string? PageTitle
    {
        get => _pageTitle;
        set
        {
            if (SetProperty(ref _pageTitle, value))
            {
                OnPropertyChanged(nameof(Title));
            }
        }
    }

    public void Navigate(Uri uri, string? displayAddress = null)
    {
        Url = uri;
        Address = displayAddress ?? uri.AbsoluteUri;
        PageTitle = displayAddress;
        IsHome = false;
    }

    public override void RefreshLocalization() => OnPropertyChanged(nameof(Title));
}
