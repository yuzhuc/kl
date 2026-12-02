
namespace Kl.Gui.ViewModels;

/// <summary>One row in the composer's reasoning-effort picker.</summary>
public sealed class ReasoningEffortOption : ObservableObject
{
    private bool _isSelected;

    public ReasoningEffortOption(string id, string label)
    {
        Id = id;
        Label = label;
    }

    public string Id { get; }
    public string Label { get; }

    public bool IsSelected
    {
        get => _isSelected;
        set => SetProperty(ref _isSelected, value);
    }
}
