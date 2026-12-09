using System;
using System.Collections.ObjectModel;
using System.Linq;
using System.Threading.Tasks;
using System.Text.Json;
using Kl.Client;
using Kl.Gui.Models;
using Kl.Gui.Services;
using Loc = Kl.Gui.Services.Localization;

namespace Kl.Gui.ViewModels;

public sealed partial class MainWindowViewModel : ObservableObject
{
    public void ToggleCodeReviewPinned()
    {
        _state.IsCodeReviewPinned = !_state.IsCodeReviewPinned;
        SaveState();
        OnPropertyChanged(nameof(IsCodeReviewPinned));
        RefreshPinnedRailItems();
    }

    public bool IsCodeReviewDraftActive => _isCodeReviewDraftActive;

    public void StartCodeReviewDraft()
    {
        Navigate(AppSection.Chat);
        _ = CloseCoreSessionQuietlyAsync();
        StartDraftSession();
        Composer = "请审查当前项目的代码变更，重点检查潜在 bug、回归风险、安全问题和缺失测试。"; // i18n-keep
        _isCodeReviewDraftActive = true;
        UpdatePinnedRailActiveState();
    }

    private bool _isReviewRunning;
    private string _reviewStatusText = Loc.T("运行审查后在此显示结果。");

    public ObservableCollection<ReviewFindingRow> ReviewFindings { get; } = [];
    public bool HasReviewFindings => ReviewFindings.Count > 0;
    public bool ShowNoReviewFindings => !HasReviewFindings;

    public int ReviewModeIndex
    {
        get => _state.ReviewMode switch
        {
            "quick" => 0,
            "strict" => 2,
            _ => 1
        };
        set
        {
            var mode = value switch { 0 => "quick", 2 => "strict", _ => "standard" };
            if (_state.ReviewMode == mode)
            {
                return;
            }
            _state.ReviewMode = mode;
            SaveState();
            OnPropertyChanged();
        }
    }

    public bool ReviewFullFiles
    {
        get => _state.ReviewFullFiles;
        set
        {
            if (_state.ReviewFullFiles == value)
            {
                return;
            }
            _state.ReviewFullFiles = value;
            SaveState();
            OnPropertyChanged();
        }
    }

    public string ReviewInstructions
    {
        get => _state.ReviewInstructions;
        set
        {
            if (_state.ReviewInstructions == value)
            {
                return;
            }
            _state.ReviewInstructions = value;
            SaveState();
            OnPropertyChanged();
        }
    }

    public string ReviewStatusText
    {
        get => _reviewStatusText;
        private set => SetProperty(ref _reviewStatusText, value);
    }

    public bool IsReviewRunning
    {
        get => _isReviewRunning;
        private set
        {
            if (SetProperty(ref _isReviewRunning, value))
            {
                OnPropertyChanged(nameof(CanRunReview));
            }
        }
    }

    public bool CanRunReview => !IsReviewRunning && !string.IsNullOrWhiteSpace(WorkspacePath);

    /// <summary>Runs Core's code review for the active workspace.</summary>
    public async Task RunReviewAsync()
    {
        if (IsReviewRunning)
        {
            return;
        }
        var workspace = WorkspacePath;
        if (string.IsNullOrWhiteSpace(workspace) || !Directory.Exists(workspace))
        {
            ReviewStatusText = Loc.T("当前项目路径不可用。");
            return;
        }

        IsReviewRunning = true;
        ReviewStatusText = Loc.T("正在审查…");
        try
        {
            var result = await _core.RunReviewAsync(
                    workspace,
                    _state.ReviewMode,
                    _state.ReviewInstructions,
                    _state.ReviewFullFiles,
                    CancellationToken.None)
                .ConfigureAwait(true);
            var rows = new List<ReviewFindingRow>();
            if (result.ValueKind == JsonValueKind.Object
                && result.TryGetProperty("findings", out var findings)
                && findings.ValueKind == JsonValueKind.Array)
            {
                foreach (var finding in findings.EnumerateArray())
                {
                    var severity = JsonRead.GetOptionalString(finding, "severity") ?? "info";
                    var file = JsonRead.GetOptionalString(finding, "file") ?? string.Empty;
                    var line = finding.TryGetProperty("line", out var lineValue)
                        && lineValue.TryGetInt32(out var parsedLine)
                        ? parsedLine
                        : 0;
                    var location = string.IsNullOrWhiteSpace(file)
                        ? "(workspace)"
                        : line > 0 ? $"{file}:{line}" : file;
                    rows.Add(new ReviewFindingRow(
                        severity,
                        location,
                        JsonRead.GetOptionalString(finding, "rule") ?? string.Empty,
                        JsonRead.GetOptionalString(finding, "evidence") ?? string.Empty,
                        JsonRead.GetOptionalString(finding, "recommendation") ?? string.Empty));
                }
            }

            ReviewFindings.Clear();
            foreach (var row in rows)
            {
                ReviewFindings.Add(row);
            }
            OnPropertyChanged(nameof(HasReviewFindings));
            OnPropertyChanged(nameof(ShowNoReviewFindings));
            ReviewStatusText = JsonRead.GetOptionalString(result, "summary")
                ?? (rows.Count == 0 ? Loc.T("审查完成：没有发现问题。") : Loc.F("审查完成：{0} 个发现。", (rows.Count)));
        }
        catch (Exception error) when (error is JsonRpcException
            or IOException
            or InvalidOperationException
            or FileNotFoundException)
        {
            ReviewStatusText = Loc.F("审查失败：{0}", (error.Message));
        }
        finally
        {
            IsReviewRunning = false;
        }
    }
}
