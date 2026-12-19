// Document history records a completed edit. While a text box is open, keep
// a separate history of the text, formatting, geometry and caret. This also
// handles keyboards that send localized key values and mobile undo events.

export function historyDirection(event) {
  if (!(event.ctrlKey || event.metaKey) || event.altKey || event.isComposing) return 0;
  const key = event.key?.toLowerCase();
  if (key === 'z') return event.shiftKey ? 1 : -1;
  if (key === 'y') return 1;
  if (!/^[a-z]$/.test(key || '')) {
    if (event.code === 'KeyZ') return event.shiftKey ? 1 : -1;
    if (event.code === 'KeyY') return 1;
  }
  return 0;
}

// Dimensions can change when fonts finish loading. They belong in the
// snapshot but must not add a history entry on their own.
export function sameContent(a, b) {
  const content = ({ x, y, w, h, ...rest }) => rest;
  return JSON.stringify(content(a)) === JSON.stringify(content(b));
}

export class EditHistory {
  constructor(obj, selection) {
    this.entries = [{ obj: structuredClone(obj), selection }];
    this.index = 0;
    this.group = null;
  }

  get canUndo() { return this.index > 0; }
  get canRedo() { return this.index < this.entries.length - 1; }

  record(obj, selection, group = null) {
    const previous = this.entries[this.index];
    if (sameContent(previous.obj, obj)) {
      previous.obj = structuredClone(obj);
      previous.selection = selection;
      return;
    }
    const merge = group && this.group && group.type === this.group.type
      && (group.type === 'composition' || (group.type === 'format' && group.gesture === this.group.gesture) || (
        group.type !== 'format' && group.time - this.group.time < 750
        && group.start === group.end
        && group.start === previous.selection[0]
        && group.end === previous.selection[1]
      ));
    const entry = { obj: structuredClone(obj), selection };
    this.entries.splice(this.index + 1);
    if (merge && this.index > 0) this.entries[this.index] = entry;
    else {
      this.entries.push(entry);
      this.index++;
    }
    if (this.entries.length > 120) {
      this.entries.shift();
      this.index--;
    }
    this.group = group;
  }

  move(direction) {
    if (direction < 0 ? !this.canUndo : !this.canRedo) return null;
    this.group = null;
    this.index += direction;
    return this.entries[this.index];
  }
}
