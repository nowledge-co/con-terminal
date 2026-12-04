//! Ordered records for one authenticated terminal surface and process epoch.
//! Authorization and epoch negotiation belong to the transport.
use std::collections::VecDeque;
use std::sync::Arc;

use tokio::sync::watch;

#[derive(Debug)]
pub struct SurfaceReadError;

/// A live parser's ordered output. Subscribe before taking the checkpoint
/// or checking replay, so an update during either operation wakes the reader.
pub trait SurfaceOutput: Send + Sync {
    fn changes(&self) -> watch::Receiver<()>;
    fn checkpoint(&self) -> Result<Record, SurfaceReadError>;
    fn replay_after(&self, sequence: u64, limit: usize) -> Option<Vec<Record>>;
}

const HEADER_BYTES: usize = 16;
pub const MAX_CHECKPOINT_BYTES: usize = 4 * 1024 * 1024;
pub const MAX_OUTPUT_BYTES: usize = 64 * 1024;
const RESIZE_BYTES: usize = 12;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Checkpoint = 1,
    Output = 2,
    Resize = 3,
    ViewportCheckpoint = 4,
}

impl Kind {
    pub fn is_checkpoint(self) -> bool {
        matches!(self, Self::Checkpoint | Self::ViewportCheckpoint)
    }

    fn accepts(self, size: usize) -> bool {
        match self {
            Self::Checkpoint | Self::ViewportCheckpoint => {
                (1..=MAX_CHECKPOINT_BYTES).contains(&size)
            }
            Self::Output => (1..=MAX_OUTPUT_BYTES).contains(&size),
            Self::Resize => size == RESIZE_BYTES,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TerminalSize {
    pub columns: u16,
    pub rows: u16,
    pub cell_width: u32,
    pub cell_height: u32,
}

impl TerminalSize {
    fn encode(self) -> Option<[u8; RESIZE_BYTES]> {
        if !(1..=1024).contains(&self.columns)
            || !(1..=1024).contains(&self.rows)
            || !(1..=1024).contains(&self.cell_width)
            || !(1..=1024).contains(&self.cell_height)
        {
            return None;
        }
        let mut bytes = [0; RESIZE_BYTES];
        bytes[..2].copy_from_slice(&self.columns.to_be_bytes());
        bytes[2..4].copy_from_slice(&self.rows.to_be_bytes());
        bytes[4..8].copy_from_slice(&self.cell_width.to_be_bytes());
        bytes[8..].copy_from_slice(&self.cell_height.to_be_bytes());
        Some(bytes)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Record {
    pub sequence: u64,
    pub kind: Kind,
    payload: Arc<[u8]>,
}

impl Record {
    pub fn payload(&self) -> &[u8] {
        &self.payload
    }

    pub fn encode(&self) -> Vec<u8> {
        let mut frame = Vec::with_capacity(HEADER_BYTES + self.payload.len());
        frame.extend([self.kind as u8, 0, 0, 0]);
        frame.extend((self.payload.len() as u32).to_be_bytes());
        frame.extend(self.sequence.to_be_bytes());
        frame.extend_from_slice(&self.payload);
        frame
    }
}

/// A memory-bounded replay journal. Desktop rendering never waits for a
/// subscriber. The caller synchronizes this journal with terminal mutation.
pub struct Journal {
    sequence: u64,
    bytes: usize,
    budget: usize,
    records: VecDeque<Record>,
}

impl Journal {
    pub fn new(budget: usize) -> Self {
        Self {
            sequence: 0,
            bytes: 0,
            budget,
            records: VecDeque::new(),
        }
    }

    /// A checkpoint is valid at this exact point in the journal. It isn't
    /// retained in the replay buffer and does not invalidate other readers.
    pub fn checkpoint(&mut self, bytes: Vec<u8>) -> Option<Record> {
        self.checkpoint_with_kind(Kind::Checkpoint, bytes)
    }

    pub fn viewport_checkpoint(&mut self, bytes: Vec<u8>) -> Option<Record> {
        self.checkpoint_with_kind(Kind::ViewportCheckpoint, bytes)
    }

    fn checkpoint_with_kind(&mut self, kind: Kind, bytes: Vec<u8>) -> Option<Record> {
        let sequence = self.sequence.max(1);
        let record = Self::checkpoint_record(sequence, kind, bytes)?;
        self.sequence = sequence;
        Some(record)
    }

    /// Assign the cursor captured with the parser state. The journal may have
    /// advanced while the snapshot was being handed off by the native owner.
    pub fn checkpoint_at(&self, sequence: u64, kind: Kind, bytes: Vec<u8>) -> Option<Record> {
        if sequence > self.sequence {
            return None;
        }
        Self::checkpoint_record(sequence, kind, bytes)
    }

    fn checkpoint_record(sequence: u64, kind: Kind, bytes: Vec<u8>) -> Option<Record> {
        if sequence == 0 || !kind.is_checkpoint() || !kind.accepts(bytes.len()) {
            return None;
        }
        Some(Record {
            sequence,
            kind,
            payload: bytes.into(),
        })
    }

    pub fn output(&mut self, bytes: &[u8]) {
        for chunk in bytes.chunks(MAX_OUTPUT_BYTES) {
            self.append(Kind::Output, chunk);
        }
    }

    pub fn resize(&mut self, size: TerminalSize) {
        if let Some(bytes) = size.encode() {
            self.append(Kind::Resize, &bytes);
        } else {
            self.invalidate();
        }
    }

    /// Invalidate replay after an out-of-band desktop mutation.
    pub fn invalidate(&mut self) {
        self.invalidate_at(self.sequence.saturating_add(1));
    }

    /// Native capture provides one cursor per callback. Keep an oversized
    /// event as a replay gap instead of assigning invented cursors to chunks.
    pub fn output_at(&mut self, sequence: u64, bytes: &[u8]) {
        self.append_at(sequence, Kind::Output, bytes);
    }

    pub fn resize_at(&mut self, sequence: u64, size: TerminalSize) {
        if let Some(bytes) = size.encode() {
            self.append_at(sequence, Kind::Resize, &bytes);
        } else {
            self.invalidate_at(sequence);
        }
    }

    pub fn invalidate_at(&mut self, sequence: u64) {
        if sequence >= self.sequence {
            self.sequence = sequence;
            self.clear_replay();
        }
    }

    fn clear_replay(&mut self) {
        self.records.clear();
        self.bytes = 0;
    }

    fn append(&mut self, kind: Kind, payload: &[u8]) {
        let Some(sequence) = self.sequence.checked_add(1) else {
            self.invalidate();
            return;
        };
        self.append_at(sequence, kind, payload);
    }

    fn append_at(&mut self, sequence: u64, kind: Kind, payload: &[u8]) {
        if sequence <= self.sequence {
            return;
        }
        if sequence - self.sequence != 1 {
            self.clear_replay();
        }
        self.sequence = sequence;
        let size = HEADER_BYTES + payload.len();
        if !kind.accepts(payload.len()) || size > self.budget {
            self.clear_replay();
            return;
        }
        while self.bytes > self.budget - size {
            let old = self.records.pop_front().expect("budget tracks records");
            self.bytes -= HEADER_BYTES + old.payload.len();
        }
        self.records.push_back(Record {
            sequence,
            kind,
            payload: Arc::from(payload),
        });
        self.bytes += size;
    }

    /// None means the remote reader needs a fresh checkpoint. Limit each
    /// delivery batch so callers cannot hold an unbounded copy of the journal.
    pub fn replay_after(&self, sequence: u64, limit: usize) -> Option<Vec<Record>> {
        if sequence > self.sequence || sequence == 0 {
            return None;
        }
        if sequence == self.sequence {
            return Some(Vec::new());
        }
        let start = self.records.front()?.sequence;
        let offset = sequence.checked_add(1)?.checked_sub(start)?;
        Some(
            self.records
                .iter()
                .skip(usize::try_from(offset).ok()?)
                .take(limit.min(64))
                .cloned()
                .collect(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn replay_keeps_order_until_the_reader_falls_behind() {
        let mut journal = Journal::new(48);
        let initial = journal.checkpoint(vec![9]).unwrap();
        assert_eq!(
            initial.encode(),
            [1, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0, 1, 9]
        );

        journal.output(b"a");
        journal.resize(TerminalSize {
            columns: 80,
            rows: 30,
            cell_width: 8,
            cell_height: 16,
        });
        let later = journal.checkpoint(vec![8]).unwrap();
        let replay = journal.replay_after(initial.sequence, 64).unwrap();
        assert_eq!(
            replay.iter().map(|r| r.kind).collect::<Vec<_>>(),
            [Kind::Output, Kind::Resize]
        );
        assert_eq!(replay[1].sequence, later.sequence);
        journal.output(b"b");
        assert!(journal.replay_after(initial.sequence, 64).is_none());
        assert_eq!(
            journal.replay_after(later.sequence, 64).unwrap()[0].payload(),
            b"b"
        );
    }

    #[test]
    fn checkpoint_keeps_the_native_cursor_when_output_arrives_before_publication() {
        let mut journal = Journal::new(1024);
        journal.invalidate();
        let captured_at = 1;
        let snapshot = b"captured screen".to_vec();
        journal.resize(TerminalSize {
            columns: 80,
            rows: 24,
            cell_width: 8,
            cell_height: 16,
        });
        journal.output(b"later PTY output");

        let record = journal
            .checkpoint_at(captured_at, Kind::Checkpoint, snapshot.clone())
            .unwrap();
        assert_eq!(record.sequence, captured_at);
        assert_eq!(record.payload(), snapshot);
        let replay = journal.replay_after(record.sequence, 8).unwrap();
        assert_eq!(replay.len(), 2);
        assert_eq!((replay[0].sequence, replay[0].kind), (2, Kind::Resize));
        assert_eq!(replay[1].sequence, 3);
        assert_eq!(replay[1].payload(), b"later PTY output");
        assert!(
            journal
                .checkpoint_at(4, Kind::Checkpoint, snapshot)
                .is_none()
        );
    }

    #[test]
    fn native_events_keep_their_cursors_across_replay_gaps() {
        let mut journal = Journal::new(2 * MAX_OUTPUT_BYTES);
        journal.invalidate_at(1);
        journal.output_at(2, &vec![b'x'; MAX_OUTPUT_BYTES + 1]);
        journal.output_at(3, b"after the large write");
        journal.output_at(2, b"late callback");
        assert!(journal.replay_after(1, 8).is_none());
        assert_eq!(journal.replay_after(2, 8).unwrap()[0].sequence, 3);

        journal.invalidate_at(4);
        journal.resize_at(
            5,
            TerminalSize {
                columns: 80,
                rows: 24,
                cell_width: 8,
                cell_height: 16,
            },
        );
        assert!(journal.replay_after(3, 8).is_none());
        assert_eq!(journal.replay_after(4, 8).unwrap()[0].kind, Kind::Resize);

        journal.output_at(7, b"after a missing callback");
        assert!(journal.replay_after(5, 8).is_none());
        assert_eq!(journal.replay_after(6, 8).unwrap()[0].sequence, 7);
    }

    #[test]
    fn oversized_event_and_out_of_band_mutation_require_checkpoint() {
        let mut journal = Journal::new(24);
        let first = journal.checkpoint(vec![9]).unwrap().sequence;
        journal.output(b"this record does not fit");
        assert!(journal.replay_after(first, 1).is_none());
        let second = journal.checkpoint(vec![9]).unwrap().sequence;
        journal.invalidate();
        journal.output(b"a");
        assert!(journal.replay_after(second, 1).is_none());
        assert!(journal.replay_after(u64::MAX, 1).is_none());
    }
}
