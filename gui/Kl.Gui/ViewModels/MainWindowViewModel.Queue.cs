using System.Collections.ObjectModel;
using System.ComponentModel;
using System.Globalization;
using System.Runtime.CompilerServices;
using System.Text.Json;
using Avalonia;
using Avalonia.Controls;
using Kl.Client;
using Kl.Gui.Models;
using Kl.Gui.Services;
using Loc = Kl.Gui.Services.Localization;

namespace Kl.Gui.ViewModels;

public sealed partial class MainWindowViewModel : ObservableObject
{
    public bool IsFollowUpQueue => _state.FollowUpMode != "steer";
    public bool IsFollowUpSteer => _state.FollowUpMode == "steer";

    public void SetFollowUpMode(string mode)
    {
        var value = mode == "steer" ? "steer" : "queue";
        if (_state.FollowUpMode == value)
        {
            return;
        }

        _state.FollowUpMode = value;
        SaveState();
        OnPropertyChanged(nameof(IsFollowUpQueue));
        OnPropertyChanged(nameof(IsFollowUpSteer));
        OnPropertyChanged(nameof(CanSend));
        OnPropertyChanged(nameof(CanQueueSend));
    }

    private readonly Queue<QueuedTurn> _queuedTurns = new();
    private bool _sendingQueuedTurn;

    public int QueuedTurnCount => _queuedTurns.Count;
    public bool HasQueuedTurns => _queuedTurns.Count > 0;

    private void NotifyQueueChanged()
    {
        OnPropertyChanged(nameof(QueuedTurnCount));
        OnPropertyChanged(nameof(HasQueuedTurns));
        OnPropertyChanged(nameof(ComposerPlaceholder));
        OnPropertyChanged(nameof(CanSend));
    }

    private void QueueTurn(string prompt, IReadOnlyList<AttachmentItemViewModel> attachments)
    {
        _queuedTurns.Enqueue(new QueuedTurn(prompt, attachments.ToList()));
        Composer = string.Empty;
        ClearAttachments();
        NotifyQueueChanged();
    }

    /// <summary>
    /// Sends queued prompts one by one. The nested SendAsync call returns here
    /// because this loop already owns the drain; that is what keeps messages
    /// queued during a later turn from being stranded.
    /// </summary>
    private async Task DrainQueuedTurnsAsync()
    {
        if (_sendingQueuedTurn)
        {
            return;
        }

        _sendingQueuedTurn = true;
        try
        {
            while (!IsBusy && _queuedTurns.Count > 0)
            {
                var next = _queuedTurns.Dequeue();
                NotifyQueueChanged();
                Composer = next.Prompt;
                foreach (var attachment in next.Attachments)
                {
                    if (!PendingAttachments.Contains(attachment))
                    {
                        PendingAttachments.Add(attachment);
                    }
                }
                OnPropertyChanged(nameof(HasPendingAttachments));
                await SendAsync().ConfigureAwait(true);
            }
        }
        finally
        {
            _sendingQueuedTurn = false;
            NotifyQueueChanged();
        }
    }

    private void ClearQueuedTurns()
    {
        if (_queuedTurns.Count == 0)
        {
            return;
        }

        _queuedTurns.Clear();
        NotifyQueueChanged();
    }
}
