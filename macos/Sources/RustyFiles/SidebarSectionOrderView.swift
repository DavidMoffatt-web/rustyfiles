import AppKit

/// The settings table moves whole sections, including ones currently hidden in the sidebar.
@MainActor
final class SidebarSectionOrderView: FlippedView, NSTableViewDataSource, NSTableViewDelegate {
    typealias Section = AppSettings.SidebarSection
    private static let rowType = NSPasteboard.PasteboardType("com.rustyfiles.sidebar-section")
    private let sections = AppSettings.sidebarSectionOrder.filter { $0 != .tags || TagsSupport.ready }
    private let table = NSTableView()
    private let scroll = NSScrollView()
    private let hint = NSTextField(wrappingLabelWithString: String(localized: "Drag sections to reorder the sidebar, or select a section and use Move Up or Move Down."))
    private lazy var up = ClosureButton(title: String(localized: "Move Up")) { [weak self] in self?.moveSelected(by: -1) }
    private lazy var down = ClosureButton(title: String(localized: "Move Down")) { [weak self] in self?.moveSelected(by: 1) }
    private lazy var reset = ClosureButton(title: String(localized: "Restore defaults")) { AppSettings.sidebarSectionOrder = AppSettings.defaultSidebarSectionOrder }
    private lazy var buttons = ControlRow([up, down, reset])
    private let nameColumn = NSTableColumn(identifier: .init("name"))
    private let visibilityColumn = NSTableColumn(identifier: .init("visible"))

    override init(frame: NSRect) {
        super.init(frame: frame)
        hint.textColor = .secondaryLabelColor
        hint.font = Metrics.textSm
        table.rowHeight = 30
        table.columnAutoresizingStyle = .firstColumnOnlyAutoresizingStyle
        table.usesAlternatingRowBackgroundColors = true
        table.setAccessibilityLabel(String(localized: "Sidebar sections"))
        nameColumn.title = String(localized: "Name")
        nameColumn.minWidth = 120
        visibilityColumn.title = String(localized: "Show")
        visibilityColumn.width = max(80, visibilityColumn.headerCell.cellSize.width + 16)
        visibilityColumn.resizingMask = []
        table.addTableColumn(nameColumn)
        table.addTableColumn(visibilityColumn)
        table.delegate = self
        table.dataSource = self
        table.registerForDraggedTypes([Self.rowType])
        table.setDraggingSourceOperationMask(.move, forLocal: true)
        table.setDraggingSourceOperationMask([], forLocal: false)
        scroll.documentView = table
        scroll.borderType = .bezelBorder
        [hint, scroll, buttons].forEach(addSubview)
        updateButtons()
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError() }

    var minWidth: CGFloat { max(280, buttons.intrinsicContentSize.width) }

    private func hintHeight(for width: CGFloat) -> CGFloat {
        ceil(hint.sizeThatFits(NSSize(width: width, height: 1000)).height)
    }

    private var listHeight: CGFloat { CGFloat(sections.count) * (table.rowHeight + table.intercellSpacing.height) + 30 }

    func height(for width: CGFloat) -> CGFloat { hintHeight(for: width) + listHeight + buttons.intrinsicContentSize.height + 16 }

    override func layout() {
        super.layout()
        let w = bounds.width
        let h = hintHeight(for: w)
        hint.frame = NSRect(x: 0, y: 0, width: w, height: h)
        scroll.frame = NSRect(x: 0, y: h + 8, width: w, height: listHeight)
        let size = buttons.intrinsicContentSize
        buttons.frame = NSRect(x: 0, y: scroll.frame.maxY + 8, width: size.width, height: size.height)
    }

    func numberOfRows(in tableView: NSTableView) -> Int { sections.count }

    func tableView(_ tableView: NSTableView, viewFor tableColumn: NSTableColumn?, row: Int) -> NSView? {
        let section = sections[row]
        if tableColumn === visibilityColumn {
            let button = ClosureButton(title: "") { AppSettings.setShowsSection(section, !AppSettings.showsSection(section)) }
            button.setButtonType(.switch)
            button.state = AppSettings.showsSection(section) ? .on : .off
            button.setAccessibilityLabel(section.title)
            return button
        }
        return NSTextField(labelWithString: section.title)
    }

    func tableViewSelectionDidChange(_ notification: Notification) { updateButtons() }

    private func updateButtons() {
        let row = table.selectedRow
        up.isEnabled = row > 0
        down.isEnabled = row >= 0 && row + 1 < sections.count
        reset.isEnabled = AppSettings.sidebarSectionOrder != AppSettings.defaultSidebarSectionOrder
    }

    private func moveSelected(by offset: Int) {
        let row = table.selectedRow
        guard sections.indices.contains(row), sections.indices.contains(row + offset) else { return }
        move(from: row, before: row + (offset > 0 ? 2 : -1))
    }

    private func move(from: Int, before: Int) {
        let shown = Self.moving(sections, from: from, before: before)
        guard shown != sections else { return }
        // Unavailable sections keep their slots instead of vanishing from the saved order.
        var updated = shown.makeIterator()
        let order = AppSettings.sidebarSectionOrder.map { sections.contains($0) ? (updated.next() ?? $0) : $0 }
        AppSettings.sidebarSectionOrder = order
    }

    static func moving(_ sections: [Section], from: Int, before: Int) -> [Section] {
        guard sections.indices.contains(from), (0...sections.count).contains(before) else { return sections }
        var result = sections
        let moved = result.remove(at: from)
        result.insert(moved, at: before > from ? before - 1 : before)
        return result
    }

    func tableView(_ tableView: NSTableView, pasteboardWriterForRow row: Int) -> NSPasteboardWriting? {
        let item = NSPasteboardItem()
        item.setString(String(row), forType: Self.rowType)
        return item
    }

    private func sourceRow(_ info: NSDraggingInfo) -> Int? {
        guard info.draggingSource as? NSTableView === table,
              let text = info.draggingPasteboard.string(forType: Self.rowType),
              let row = Int(text), sections.indices.contains(row) else { return nil }
        return row
    }

    func tableView(_ tableView: NSTableView, validateDrop info: NSDraggingInfo, proposedRow row: Int,
                   proposedDropOperation operation: NSTableView.DropOperation) -> NSDragOperation {
        guard let from = sourceRow(info), (0...sections.count).contains(row), row != from, row != from + 1 else { return [] }
        tableView.setDropRow(row, dropOperation: .above)
        return .move
    }

    func tableView(_ tableView: NSTableView, acceptDrop info: NSDraggingInfo, row: Int,
                   dropOperation: NSTableView.DropOperation) -> Bool {
        guard let from = sourceRow(info), dropOperation == .above else { return false }
        // Saving rebuilds the settings page; let AppKit finish the drop first.
        DispatchQueue.main.async { [self] in move(from: from, before: row) }
        return true
    }
}
