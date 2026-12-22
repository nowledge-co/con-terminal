# con mobile

This working design describes the mobile remote-terminal preview. Treat desktop adoption as a separate design review after mobile acceptance.

## Reading the terminal

The terminal occupies the largest continuous surface. Keep its cell grid, cursor, selection and scroll gestures clear of floating controls. Use OpenMono Nerd for cells and the system UI face for navigation. Device appearance selects Paper Light or Flexoki Dark. The explicit desktop appearance option also applies to pane previews.

The header identifies the surface first and its location second. Keep the disclosure mark next to the surface name, even when the path is longer. Keep the illustrated terminal emblem in the session list. In the compact header, use the surface’s own mark in a quiet inset tile, with the terminal glyph as fallback. Use the paired emblem only where a tap opens multiple panes. A 44 CSS pixel hit target can contain a much smaller visible glyph.

## Desktops

The native desktop picker uses an inline title and a single readable column on phones, tablets and foldables. Lead with the saved host when there is one. Keep scanning and entering a link together, with one short instruction below. Match Sessions with a neutral face, rounded groups and inset dividers. Keep update and alert actions separate from pairing.

## Rounded displays and safe areas

Let the workspace background continue into the status and gesture areas. Keep text, terminal cells and touch targets within the safe area. The workspace or phone terminal frame owns the side and bottom insets. The terminal grid, scroll thumb and input rail use only their own component padding inside that frame. A keyboard that already covers the bottom edge consumes that part of the safe area. Short landscape uses a 44px toolbar row and brings the terminal material to the screen edge. Let decorative corners clip naturally. In phone portrait, the system screen mask owns the bottom curve, with the terminal surface extending under the gesture area. Inset the grid, scroll thumb and controls to keep text and touch targets clear of hardware and system gestures. The system insets and hinge segments determine usable space across device shapes.

## Edges and input

The inset phone frame uses 22px corners when it has visible outer edges. On tablets and unfolded phones in docked or focused layouts, the viewport owns one 20px curve and a non-interactive hairline above the scrolling canvas. Keep the transparent shell square so it cannot clip that line. On inset phones, a 3px inset follows the viewport’s 19px radius. The viewport owns its border so the top edge survives clipping. The input rail sits 6px inside its side and bottom edges, with a 16px radius. The common center of these curves keeps the gap even through the corners. The rail owns the highlight and shadow. The draft text sits directly on that material. The caret identifies the insertion point, and keyboard focus marks the perimeter of the whole rail. Buttons retain their own keyboard focus indicators.

Copy and Insert share a shallow diagonal pearl highlight and a high-contrast ink label. Show keyboard focus around the selection field with a muted ink ring. Preserve the system highlight in forced-color mode.

Keep a short draft in one 44px field above its actions. Let only the field grow for longer text and scroll once it reaches its height limit. Insert pastes the draft. Return sends the terminal key separately. During direct IME composition, cover the block cursor edge to edge with the terminal background and use its foreground for marked text. Keep the key row stationary. Saved input belongs in Terminal options with a discreet availability dot and a separate review sheet. Only committed text goes to the terminal.

Use elevation for the input rail. Keep trailing title actions on the navigation surface. Connecting and reconnecting temporarily occupy the location line beneath the title. Use graphite text, neutral surfaces and blue for interaction. Program colors belong to the terminal. Read-only sessions expose viewing tools. A control-capable session uses a single keyboard icon to open or hide input. A deliberate touch on the live input line or the keyboard action focuses input and requests the lease in the same gesture. Show one shared shortcut row above the keyboard by default. Pin Return and the Compose pencil while keys scroll on small screens. Show Return in the title only when the user hides the row. Clear one-shot Ctrl when leaving the row. The title rail uses 30px circular faces with 44px targets. Keep the terminal at full height above the system keyboard. All terminal options use the same labeled icon rows. Compose text and Terminal keys are optional actions in that menu. Use a 30px neutral face inside a 44px touch target. Keep the split-pane switcher in the toolbar with the same alignment and hit area. On iPad, fit the selected terminal to the available width. The Sessions icon toggles the docked sidebar on wide layouts and opens the list on narrow layouts. On a continuous display the sidebar width and spacing ease together, and hidden navigation leaves the focus order immediately. Keep the Sessions landmark accessible without a visible title. A small pulse glyph accompanies connection changes in the location line. On phones, Back to live floats above the bottom gesture area while reading history and returns focus to the viewport. At the live tail, the control disappears.

Reserve vertical touch drags on a scrollable terminal for scrolling. A second finger can join after the first, and small changes in separation are normal. Keep horizontal panning and pinch zoom available. A mouse-aware TUI receives wheel events at a visible grid cell. Regular shell history scrolls locally and shows its position on the edge. A compact floating handle appears on the trailing edge while scrolling or on keyboard focus. During a drag, it tracks the history position and shows a small sample from the already rendered grid. Keep the idle indicator narrow, expand it during a drag or keyboard focus, and fade it after use. Keep previews out of the accessibility tree. Keep the Return glyph centered in the same face and hit target as the keyboard action.

First connection shows one centered status while workspace discovery and terminal preparation run together. Browsing Sessions keeps the selected terminal and its active stream. The terminal's initial replay uses the same hierarchy inside the viewport. When a previously painted terminal reconnects, keep that frame and use the title's location line for status. A delayed or failed connection provides its state and a retry where one is needed. Reduced motion leaves the progress mark still.

Session cards and compact rows use a neutral face, a soft upper highlight, and a small contact shadow. The active row carries color in its terminal emblem. For path-only titles, lead with the final directory name and show a compact parent path beneath it. Keep the full path available to assistive technology. When several terminals repeat the card’s directory, show the directory once and number those terminals within the card. For host-control pairings, the plus in Sessions opens New terminal. Name the source above New tab, Split right and Split down. Explicit creation selects the result in the paired desktop window and on the phone. Browsing Sessions alone leaves desktop focus in place.

## Choosing a pane

The sheet title names the destination, **Panes**. Its secondary line names the tab. Keep the heading and previews on the same leading alignment. Each pane has one primary target containing a checkpoint preview and its surface name. Other stacked surfaces are separate named targets below it.

Use the blue-to-lilac material on selected pane preview frames and identity tiles. Use `--current-surface` for that fill, `--current-edge` for the top light and lower contact edge, and `--current-ink` for the symbol. Give each preview the same 3px inset. The terminal sample keeps its own palette. Keyboard focus retains its independent high-contrast outline. Let content and typography differentiate siblings. The terminal sample covers up to 36 columns and 12 rows around the cursor's vertical position. A wide host should still produce recognizable terminal marks. A preview failure retains the named selection target.

On phones the sheet uses two columns, switching below 350px to rows with the image beside its caption. Allow long names to wrap and a tall inventory to scroll. Keep system safe areas clear. On dismissal return focus to the opener if it still exists.

## Settings

On phones, Settings rises from the bottom edge. Keep a leading close action and dismiss on an intentional tap outside the sheet. On wide screens it is a compact dialog, placed on the appropriate segment when there is a hinge. Use the workspace palette, the Panes heading scale and a circular close control with the same face as terminal toolbar actions. Use the Sessions card highlight and contact shadow for preference groups. Settings icons use neutral tiles with a subtle upper edge. Group appearance and keyboard preferences on a shared surface with hairlines beginning at the text edge. Keep muted native picker values and chevrons on the trailing edge. On very narrow screens the value can sit below the label. Stack notifications and the desktop switch in a separate group when available, with the desktop switch opening as a full-width navigation row.

## Reviewing a change

Inspect actual rendered surfaces in both appearances. Exercise a short and multiline draft, IME composition, attachment selection, a scrollback return and a view-only session. Open the pane sheet from both the header and Sessions, select a stacked surface, and test long names and unavailable snapshots. Compare a narrow phone, an ordinary phone and a docked tablet. Check real mobile keyboards and safe areas on hardware before declaring mobile interaction accepted.

Keep the keyboard action in the same toolbar position while typing. Browsing and switching terminals leave input ownership with the current writer. Settings and pane sheets settle by 8px on entry and exit. Reduced motion uses immediate state changes.

Sessions reflects the authorized workspace. Single surfaces get compact cards, stacks share an inset separator aligned to their labels, and split tabs open live pane previews. Reuse each surface’s desktop presentation icon for lists and preview captions. Renaming a surface changes its label only.

Dock Sessions on wide layouts from 720 × 540 CSS pixels. On iPad, use two columns in landscape from 960 CSS pixels. Remember the docked sidebar choice across rotation and reload. Short landscape phones keep a single header and a full-width terminal. Across a book hinge, keep each dialog on its opening control’s segment. When the sidebar is hidden, the terminal can use both adjacent segments. An occluding hinge keeps the terminal on its own segment. In tabletop posture, keep output above the hinge and controls and dialogs below. Preserve the selected surface and an open draft across rotation and folding.

In landscape, separate the return action, session identity and trailing tools into compact floating groups above the uninterrupted terminal. Docked layouts align the Sessions and terminal headings on one baseline and put connection state beside the session title. Keep the Paper Light or Flexoki Dark palette inside the terminal while the surrounding navigation retains the mobile materials.

Use compact Bold directional symbols and Duotone object symbols at handset sizes. Put the pane identity at the leading edge of its caption and the check on its tinted disc at the trailing edge. The preview itself stays unobstructed. Preserve official agent marks and retain the 44px action target.

The keyboard icon opens direct terminal input. Compose text keeps dictation, revisions and selection local until Insert. Recovered input belongs to its original surface and requires an explicit insert.

Pairing, confirmation and reconnection use the workspace canvas and action colors even before a workspace is available. Keep a terminal selection on one inset reading surface and label the copy action with its current scope.


### Desktop pairing surfaces

The terminal artwork and grouped verification digits identify the pairing flow on both screens. The artwork carries the saturated colour. Give the invitation panel a broad wash of one cool hue, then let it fall away into the canvas. Use a neutral surface for supporting groups.

Give the principal action an ink face and a contrasting label. Permission changes, platform choices and cancellation sit directly on the surrounding surface. Keep their hit areas generous even where the resting control consists of a single word. Pointer hover and press use increasing neutral fill. Desktop keyboard focus underlines the action label without changing its dimensions. On the phone, primary actions have a 46px minimum hit height. A separate focus outline follows keyboard navigation and adopts the system highlight in forced colours. Reserve colourful gradients for larger compositions where the transition has room to breathe.
Give the QR code an uninterrupted white quiet zone in both themes. Place the active permission beside the private code and keep companion downloads in a separate group. A public download code never grants terminal access; its copy action must say what it copies.

### Android pairing and window edges

Align the con mark beside the heading and its instruction. Follow it with the QR action. Put the link and its Connect action on one row. Keep the form near the top and cap its reading width on an unfolded device. Match the status and navigation symbols to the surrounding light or dark canvas.

Apply the top and side system insets once in the native frame. Dispatch inset changes to WebView with those edges cleared. Keep bottom and keyboard insets available to WebView when its version handles them. Check both Pixel Fold displays because switching posture changes the applicable window bounds and cutout.

## Appearance and Compose

Use the renderer’s terminal palette for each theme preview. Compare identical prompt, command and diff lines in OpenMono Nerd. Align a thin strip of all 16 ANSI colors with the sample text, in the same order as desktop. Keep the selection mark beside the name, centered even when it wraps, so it never tints or obscures the sample. Show the current choice in the collapsed Appearance row, and use terminal samples and a check to distinguish choices when expanded. The device preview follows the OS; the desktop option represents a live host palette.

Give an editable draft the full width of its surface from the first line. Keep the mode and attachment controls on one stable row with Insert and Return at the trailing edge. The field grows to a bounded height and then scrolls independently. Keep dictation and IME revisions local until Insert. Keep Return separate so reviewing a draft cannot submit the terminal prompt.

## Sheet continuity

Settings, pane previews and creation share one dismissal gesture. Both press and release must land outside the sheet. Keep previews painted through dismissal and restore focus to the opener when it still exists. Reduced motion must preserve the same final state without waiting for a timer.
