// A list a project keeps beside its blocks, such as its tunes and its functions. Each is saved
// with the project, changes as an edit that can be undone, and goes along with the blocks that
// use it when they are copied to another project.

const Blockly = globalThis.Blockly;

/** A change to one of a project's lists, so it can be undone like any other edit. */
class ListChanged extends Blockly.Events.Abstract {
  constructor(list, workspace, before, after) {
    super();
    this.type = `${list.name}_changed`;
    this.isBlank = false;
    this.workspaceId = workspace.id;
    this.recordUndo = Blockly.Events.getRecordUndo();
    this.group = Blockly.Events.getGroup();
    this.zonkList = list;
    this.before = before;
    this.after = after;
  }

  isNull() {
    return false;
  }

  run(forward) {
    this.zonkList.show(Blockly.Workspace.getById(this.workspaceId), forward ? this.after : this.before);
  }
}

/**
 * Makes a list a project keeps. `name` is what it is saved under, and `key` what a copy of some
 * blocks keeps its part of the list under. `follow` brings the blocks up to date after the list
 * changed. `usedBy` gives the items some blocks use, and `bring` adds copied items a project
 * doesn't have yet.
 */
export function projectList(name, { key, follow, usedBy, bring }) {
  const lists = new WeakMap();
  const list = {
    name,
    key,
    usedBy,
    bring,
    /** The list of a workspace, or of the one a drawer belongs to. */
    of: (workspace) => lists.get(workspace?.targetWorkspace ?? workspace) ?? [],
    /** Uses these items, and brings the blocks up to date. Undo and redo come here too. */
    show(workspace, items) {
      lists.set(workspace, items);
      follow(workspace);
    },
    /** Changes the list, as an edit that can be undone. */
    change(workspace, items) {
      const before = list.of(workspace);
      list.show(workspace, items);
      Blockly.Events.fire(new ListChanged(list, workspace, before, items));
    },
  };
  // The list loads before the blocks, because blocks name its items.
  Blockly.serialization.registry.register(name, {
    priority: Blockly.serialization.priorities.BLOCKS + 1,
    save: (workspace) => (list.of(workspace).length > 0 ? list.of(workspace) : null),
    load: (saved, workspace) => lists.set(workspace, Array.isArray(saved) ? saved : []),
    clear: (workspace) => lists.delete(workspace),
  });
  return list;
}

/** What a copy of these blocks takes along from each list: the items the blocks use. */
export function carried(lists, workspace, blocks) {
  return Object.fromEntries(lists.map((list) => [list.key, list.usedBy(workspace, blocks)]));
}

/** Adds what a copy took along to the project it is pasted in. */
export function bringAll(lists, workspace, copied) {
  for (const list of lists) list.bring(workspace, copied?.[list.key] ?? []);
}
