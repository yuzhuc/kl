//! Recall queued prompts into the composer and return them to the queue.

use super::*;

impl AppState {
    pub(super) fn edit_latest_queued_prompt(&mut self) -> Vec<AppAction> {
        if self.popup.is_some() || !self.modals.is_empty() || self.queue.is_empty() {
            return Vec::new();
        }
        let Some(queued) = self.queue.pop_back() else {
            return Vec::new();
        };
        let queue_id = queued.id.clone();
        if !self.queue_edit.in_edit {
            self.queue_edit = QueueEditState {
                in_edit: true,
                saved_composer: self.composer.text.clone(),
                saved_cursor: self.composer.cursor,
                saved_attachments: self.pending_attachments.clone(),
            };
        }
        let combined = if self.composer.text.trim().is_empty() {
            queued.text
        } else if queued.text.trim().is_empty() {
            self.composer.text.clone()
        } else {
            format!("{}\n{}", queued.text, self.composer.text)
        };
        self.composer.set_text(combined);
        let mut attachments = queued.attachments;
        if attachments.is_empty() {
            attachments = queued
                .attachment_ids
                .into_iter()
                .map(|attachment_id| PendingAttachment {
                    temp_id: 0,
                    name: format!("attachment {attachment_id}"),
                    media_type: "application/octet-stream".to_owned(),
                    kind: AttachmentKind::Text,
                    byte_len: 0,
                    attachment_id: Some(attachment_id),
                    uploading: false,
                    preview: None,
                })
                .collect();
        }
        for mut attachment in attachments {
            if self
                .pending_attachments
                .iter()
                .any(|existing| existing.attachment_id == attachment.attachment_id)
            {
                continue;
            }
            attachment.temp_id = self.next_temp_id;
            self.next_temp_id += 1;
            attachment.uploading = false;
            self.pending_attachments.push(attachment);
        }
        self.popup = None;
        vec![self.rpc_action(
            RpcTag::QueueRemove {
                session_id: self.snapshot.session_id.clone(),
                queue_id: queue_id.clone(),
            },
            methods::QUEUE_REMOVE,
            json!({
                "session_id": self.snapshot.session_id,
                "queue_id": queue_id,
            }),
        )]
    }

    pub(super) fn return_queued_edit(&mut self) -> Vec<AppAction> {
        if !self.queue_edit.in_edit {
            return Vec::new();
        }
        let saved = std::mem::take(&mut self.queue_edit);
        let edited = self.composer.text.clone();
        let attachments = self.pending_attachments.clone();
        self.composer.set_text(saved.saved_composer);
        self.composer.cursor = saved.saved_cursor.min(self.composer.text.len());
        self.pending_attachments = saved.saved_attachments;
        let mut actions = Vec::new();
        if !edited.trim().is_empty() {
            let attachment_ids = attachments
                .iter()
                .filter_map(|attachment| attachment.attachment_id.clone())
                .collect();
            let queued = self.make_queued_prompt(edited, attachment_ids, attachments);
            self.queue.push_back(queued.clone());
            actions.push(self.queue_enqueue_action(queued));
        }
        self.popup = None;
        actions
    }

    pub(super) fn reset_queue_edit(&mut self) {
        self.queue_edit = QueueEditState::default();
    }
}
