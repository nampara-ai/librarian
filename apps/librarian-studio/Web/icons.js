(() => {
  'use strict';

  const ns = 'http://www.w3.org/2000/svg';
  const ring = 'M12 2.5a9.5 9.5 0 1 0 0 19a9.5 9.5 0 1 0 0-19Z';
  const frame = 'M3 4h18v16H3Z';
  const page = 'M5 2.5h9l5 5v14H5ZM14 3v5h5';
  const lens = 'M10 3a7 7 0 1 0 0 14a7 7 0 1 0 0-14ZM15 15l6 6';
  const shield = 'M12 2l8 3v6q0 7-8 11-8-4-8-11V5Z';
  const tick = 'M8 12l3 3 5-6';
  const hands = 'M12 7v5l3 2';
  const rotateLeft = 'M3 9A9 9 0 1 1 3 15M3 3v6h6';
  const paths = {
    logo: 'M3 5l5-2 13 3v12L8 15l-5 2ZM8 3v12M3 17v3l5-2 12 3M12 7l6 1.4',
    pages: 'M8 3h12v14H8ZM4 7v14h12M11 7h6m-6 4h4',
    sections: 'M4 5h4M12 5h8M6 9v10h4M6 12h4M14 12h6M14 19h6',
    search: lens,
    issues: 'M3 3h18v14H10l-5 4v-4H3ZM12 7v3m0 3v.1',
    review: 'M8 5H4v16h16V5h-4M8 3h8v4H8ZM8 14l3 3 5-6',
    layers: 'M2 8l10-5 10 5-10 5ZM3 12l9 4.5 9-4.5M3 16l9 4.5 9-4.5',
    settings: 'M3 6h4m4 0h10M3 12h10m4 0h4M3 18h4m4 0h10M7 4h4v4H7ZM13 10h4v4h-4ZM7 16h4v4H7Z',
    home: 'M2 11l10-8 10 8M5 9v12h5v-7h4v7h5V9',
    plus: 'M4 12h16M12 4v16',
    minus: 'M4 12h16',
    chevronDown: 'M6 9l6 6 6-6',
    chevronRight: 'M9 6l6 6-6 6',
    chevronUp: 'M6 15l6-6 6 6',
    prev: 'M15 5l-7 7 7 7',
    next: 'M9 5l7 7-7 7',
    close: 'M5 5l14 14M19 5L5 19',
    check: 'M3 12l6 6L21 6',
    copy: 'M8 8h13v13H8ZM4 16H3V3h13v1',
    edit: 'M3 21l1-5L17 3l4 4L8 20ZM14 6l4 4',
    trash: 'M3 6h18M9 6V3h6v3M5 6l1 15h12l1-15M10 10v7m4-7v7',
    undo: 'M9 4L3 10l6 6M3 10h10q8 0 8 9',
    redo: 'M15 4l6 6-6 6M21 10H11q-8 0-8 9',
    arrowUp: 'M12 21V3M5 10l7-7 7 7',
    arrowDown: 'M12 3v18M5 14l7 7 7-7',
    arrowRight: 'M3 12h18M14 5l7 7-7 7',
    arrowLeft: 'M21 12H3M10 5l-7 7 7 7',
    expand: 'M14 4h6v6M20 4l-7 7M4 14v6h6M4 20l7-7',
    fit: 'M3 8V3h5m8 0h5v5M3 16v5h5m8 0h5v-5M8 7h8v10H8Z',
    source: page + 'M9 12h6m-6 4h5',
    text: 'M4 8V4h16v4M12 4v16M8 20h8',
    image: frame + 'M3 17l6-6 5 5 3-3 4 4M16 7a1.5 1.5 0 1 0 0 3a1.5 1.5 0 1 0 0-3Z',
    table: frame + 'M3 9h18M3 14h18M10 9v11',
    code: 'M7 7l-5 5 5 5M17 7l5 5-5 5M14 4l-4 16',
    crop: 'M6 2v16h16M2 6h16v16',
    move: 'M2 12h20M12 2v20M5 9l-3 3 3 3M19 9l3 3-3 3M9 5l3-3 3 3M9 19l3 3 3-3',
    swap: 'M3 8h18l-5-5M21 16H3l5 5',
    addText: 'M3 8V4h13v4M9.5 4v16M6 20h6M15 15h7m-3.5-3.5v7',
    eye: 'M2 12Q12-2 22 12Q12 26 2 12ZM12 9a3 3 0 1 0 0 6a3 3 0 1 0 0-6Z',
    more: 'M5 11.5v1M12 11.5v1M19 11.5v1',
    folder: 'M3 5h7l2 3h9v12H3Z',
    open: 'M3 19V5h7l2 3h7M3 19l3-8h16l-3 8Z',
    file: page,
    save: 'M3 3h13l5 5v13H3ZM8 3v6h7V3M7 21v-8h10v8',
    download: 'M12 3v12M7 10l5 5 5-5M4 16v5h16v-5',
    upload: 'M12 15V3M7 8l5-5 5 5M4 16v5h16v-5',
    keyboard: 'M2 5h20v14H2ZM6 9h.1M10 9h.1M14 9h.1M18 9h.1M6 12h.1M10 12h.1M14 12h.1M18 12h.1M8 15h8',
    refresh: 'M4 10a8.5 8.5 0 0 1 16-2l1 2m0-6v6h-6M20 14a8.5 8.5 0 0 1-16 2l-1-2m0 6v-6h6',
    rotate: 'M21 9A9 9 0 1 0 21 15M21 3v6h-6',
    rotateLeft,
    clock: ring + hands,
    spark: 'M10 4q1 8 8 9-7 1-8 9-1-8-8-9 7-1 8-9ZM19 2v6m-3-3h6',
    stop: 'M5 5h14v14H5Z',
    info: ring + 'M12 7v.2M10 11h2v6m-2 0h4',
    alert: 'M12 3l10 18H2ZM12 10v4m0 3v.2',
    lock: 'M5 10h14v11H5ZM8 10V7a4 4 0 0 1 8 0v3M12 14v3',
    shield,
    checkCircle: ring + tick,
    cursor: 'M4 3l16 9-7 1 4 7-3 1.5-4-7L6 20Z',
    hand: 'M7 13V6a1.75 1.75 0 0 1 3.5 0v5M10.5 6V4a1.75 1.75 0 0 1 3.5 0v7M14 6a1.75 1.75 0 0 1 3.5 0v6M17.5 9a1.75 1.75 0 0 1 3.5 0v5q0 7-7 7h-2q-4 0-6-4l-3-5q-1-3 2-2l2 3',
    pin: 'M10 3l11 11M12 5l-5 6H4l9 9v-3l6-5M8 16l-6 6',
    split: 'M4 12h4c5 0 4-7 10-7h3m-3-3 3 3-3 3M8 12c5 0 4 7 10 7h3m-3-3 3 3-3 3',
    join: 'M3 5h3c5 0 5 7 10 7h5M3 19h3c5 0 5-7 10-7M17 8l4 4-4 4',
    link: 'M9 10l5-5a3.54 3.54 0 0 1 5 5l-3 3M15 14l-5 5a3.54 3.54 0 0 1-5-5l3-3M9 15l6-6',
    external: 'M10 5H4v15h15v-6M14 3h7v7m0-7L10 14',
    zoom: lens,
    zoomIn: lens + 'M7 10h6M10 7v6',
    zoomOut: lens + 'M7 10h6',
    command: 'M8 8H5.5A2.5 2.5 0 1 1 8 5.5v13A2.5 2.5 0 1 1 5.5 16h13a2.5 2.5 0 1 1-2.5 2.5v-13A2.5 2.5 0 1 1 18.5 8Z',
    grid: 'M3 3h7v7H3ZM14 3h7v7h-7ZM3 14h7v7H3ZM14 14h7v7h-7Z',
    sidebar: frame + 'M9 4v16',
    inspector: frame + 'M15 4v16',
    width: 'M3 4v16M21 4v16M6 12h12M9 9l-3 3 3 3M15 9l3 3-3 3',
    center: 'M3 5h18M7 10h10M3 15h18M8 20h8',
    book: 'M12 6Q8 3 2 4v15q6-1 10 2 4-3 10-2V4q-6-1-10 2v15',
    list: 'M4 6h.4M4 12h.4M4 18h.4M9 6h12M9 12h12M9 18h12',
    columns: frame + 'M12 4v16',
    alignLeft: 'M3 5h18M3 10h11M3 15h18M3 20h9',
    bold: 'M6 4h7a4 4 0 0 1 0 8H6M13 12h1a4 4 0 0 1 0 8H6V4',
    italics: 'M11 4h9M4 20h9M15 4L9 20',
    flag: 'M5 22V4c5-5 9 5 15 0v10c-6 5-10-5-15 0',
    clear: 'M9 5h13v14H9l-7-7ZM12 9l6 6m0-6-6 6',
    menu: 'M3 6h18M3 12h18M3 18h18',
    busy: 'M12 3a9 9 0 1 1-9 9',
    help: ring + 'M9 9a3 3 0 1 1 5 2.2q-2 1.3-2 2.8m0 3v.2',
    dot: 'M12 9a3 3 0 1 0 0 6a3 3 0 1 0 0-6Z',
    maximize: 'M3 9V3h6m6 0h6v6M3 15v6h6m6 0h6v-6',
    archive: 'M2 4h20v5H2ZM4 9v12h16V9M9 13h6',
    terminal: frame + 'M7 9l3 3-3 3m6 0h4',
    cpu: 'M5 5h14v14H5ZM9 9h6v6H9ZM9 2v3m6-3v3M9 19v3m6-3v3M2 9h3m-3 6h3M19 9h3m-3 6h3',
    server: 'M3 4h18v6H3ZM3 14h18v6H3ZM7 7h1M7 17h1',
    shieldCheck: shield + tick,
    history: rotateLeft + hands,
    drag: 'M9 5v1M15 5v1M9 11.5v1M15 11.5v1M9 18v1M15 18v1'
  };

  window.studioIcon = function studioIcon(name, size = 16) {
    const svg = document.createElementNS(ns, 'svg');
    const side = Number.isFinite(size) && size > 0 ? String(size) : '16';
    svg.setAttribute('width', side);
    svg.setAttribute('height', side);
    svg.setAttribute('viewBox', '0 0 24 24');
    svg.setAttribute('fill', 'none');
    svg.setAttribute('stroke', 'currentColor');
    svg.setAttribute('stroke-width', '1.8');
    svg.setAttribute('stroke-linecap', 'round');
    svg.setAttribute('stroke-linejoin', 'round');
    svg.setAttribute('aria-hidden', 'true');
    svg.setAttribute('focusable', 'false');

    const path = document.createElementNS(ns, 'path');
    const known = typeof name === 'string' && Object.hasOwn(paths, name);
    path.setAttribute('d', known ? paths[name] : paths.help);
    svg.append(path);
    return svg;
  };
})();
