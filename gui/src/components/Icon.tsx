import type { ReactNode } from "react";

interface IconDef {
  body: ReactNode;
  viewBox: string;
  strokeWidth: number;
}

const stroke = (d: string, viewBox: string, strokeWidth = 1.4): IconDef => ({
  body: <path d={d} />,
  viewBox,
  strokeWidth,
});

const legacy = (body: ReactNode, strokeWidth = 1.6): IconDef => ({
  body,
  viewBox: "0 0 24 24",
  strokeWidth,
});

const P: Record<string, IconDef> = {
  panelLeft: stroke("M6.5 4H17.5A2.5 2.5 0 0 1 20 6.5V17.5A2.5 2.5 0 0 1 17.5 20H6.5A2.5 2.5 0 0 1 4 17.5V6.5A2.5 2.5 0 0 1 6.5 4Z M9 4V20", "4 4 16 16"),
  panelRight: stroke("M6.5 4H17.5A2.5 2.5 0 0 1 20 6.5V17.5A2.5 2.5 0 0 1 17.5 20H6.5A2.5 2.5 0 0 1 4 17.5V6.5A2.5 2.5 0 0 1 6.5 4Z M15 4V20", "4 4 16 16"),
  chevL: stroke("M15 5L8 12L15 19 M4.5 12 M18.5 12", "4.5 5 14 14"),
  chevR: stroke("M9 5L16 12L9 19 M5.5 12 M19.5 12", "5.5 5 14 14"),
  chevD: stroke("M7 9L12 14L17 9 M12 6.5 M12 16.5", "7 6.5 10 10"),
  chevU: stroke("M7 15L12 10L17 15 M12 6.5 M12 17.5", "7 6.5 10 10"),
  search: stroke("M10.5 4A6.5 6.5 0 1 0 10.5 17A6.5 6.5 0 1 0 10.5 4 M15.5 15.5L21 21", "4 4 17 17"),
  bell: stroke("M12 3A5 5 0 0 0 7 8V12L5 15H19L17 12V8A5 5 0 0 0 12 3Z M10 18A2 2 0 0 0 14 18 M3.5 11.5 M20.5 11.5", "3.5 3 17 17"),
  compose: stroke("M12 3H5a2 2 0 0 0-2 2v14a2 2 0 0 0 2 2h14a2 2 0 0 0 2-2v-7 M18.375 2.625a1 1 0 0 1 3 3l-9.013 9.014a2 2 0 0 1-.853.505l-2.873.84a.5.5 0 0 1-.62-.62l.84-2.873a2 2 0 0 1 .505-.853z", "2.625 2.625 18.75 18.75"),
  squarePen: stroke("M12 3H5A2 2 0 0 0 3 5V19A2 2 0 0 0 5 21H19A2 2 0 0 0 21 19V12 M18.375 2.625A2.121 2.121 0 1 1 21.375 5.625L12 15L8 16L9 12Z", "2.625 2.625 18.75 18.75"),
  library: stroke("M3 3.6a2 2 0 0 1 2-2h14a2 2 0 0 1 2 2v14a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z M9 1.6v18 M15 1.6v18", "3 1.6 18 18"),
  review: stroke("M6 3.2A2.4 2.4 0 1 0 6 8A2.4 2.4 0 1 0 6 3.2 M6 8V16 M6 16A2.4 2.4 0 1 0 6 20.8A2.4 2.4 0 1 0 6 16 M18.6 16A2.4 2.4 0 1 0 18.6 20.8A2.4 2.4 0 1 0 18.6 16 M12.6 3.4H15.4C17.6 3.4 19.4 5.2 19.4 7.4V16", "3.6 3.2 17.4 17.6"),
  plugin: stroke("M4 4H10V10H4Z M14 4H20V10H14Z M9 14H15V20H9Z", "4 4 16 16"),
  railPlugin: stroke("M12 8a4 4 0 1 0 0 8a4 4 0 1 0 0-8 M16 8v5a3 3 0 0 0 6 0v-1a10 10 0 1 0-4 8", "2 2 20 20"),
  dots: stroke("M3.45 12A0.55 0.55 0 1 0 4.55 12A0.55 0.55 0 1 0 3.45 12 M11.45 12A0.55 0.55 0 1 0 12.55 12A0.55 0.55 0 1 0 11.45 12 M19.45 12A0.55 0.55 0 1 0 20.55 12A0.55 0.55 0 1 0 19.45 12 M3.45 3.45 M20.55 20.55", "2.9 2.9 18.2 18.2", 1.25),
  folder: stroke("M3 5H9L11 7H21V19H3Z M12 3 M12 21", "3 3 18 18", 1.35),
  workspaceFolder: stroke("M20 19A2 2 0 0 0 22 17V8A2 2 0 0 0 20 6H12.1A2 2 0 0 1 10.4 5.1L9.6 4.8A2 2 0 0 0 7.9 4H4A2 2 0 0 0 2 6V17A2 2 0 0 0 4 19Z", "2 4 20 15"),
  clock: stroke("M12 3A9 9 0 1 0 12 21A9 9 0 1 0 12 3 M12 7V12L15 14", "3 3 18 18"),
  gear: stroke("M12 2L14 4L17 3L18 6L21 7L20 10L22 12L20 14L21 17L18 18L17 21L14 20L12 22L10 20L7 21L6 18L3 17L4 14L2 12L4 10L3 7L6 6L7 3L10 4Z M12 8A4 4 0 1 0 12 16A4 4 0 1 0 12 8", "2 2 20 20"),
  plus: stroke("M12 5V19 M5 12H19", "5 5 14 14"),
  paperclip: legacy(<path d="m21.44 11.05-9.19 9.19a6 6 0 0 1-8.49-8.49l8.57-8.57A4 4 0 1 1 18 8.84l-8.59 8.57a2 2 0 0 1-2.83-2.83l8.49-8.48" />),
  arrowUp: stroke("M12 19V5 M6 11L12 5L18 11 M5 12 M19 12", "5 5 14 14", 1.9),
  arrowDown: stroke("M12 4.5V16 M6.5 10.5L12 16L17.5 10.5", "6.5 4.5 11 11.5"),
  back: stroke("M19 12H5 M12 19L5 12L12 5", "4.5 4.5 15 15", 1.6),
  mic: stroke("M4.45 4.05A2.55 2.55 0 0 1 9.55 4.05V7.4A2.55 2.55 0 0 1 4.45 7.4Z M2.2 9.3V10.6C2.7 11.9 5.0 13.9 7 13.4C9.0 13.9 11.3 11.9 11.8 10.6V9.3 M7 13.4V14.2", "0 0 14 16"),
  shield: stroke("M12 3L20 6V12C20 16.4 16.6 20 12 21C7.4 20 4 16.4 4 12V6Z M3 3 M21 21", "3 3 18 18"),
  alert: stroke("M6 12A6 6 0 1 0 18 12A6 6 0 1 0 6 12 M12 8V12.4 M12 15.5V15.7", "6 6 12 12"),
  check: stroke("M5 12.5L10 17.5L19 7 M12 5.25 M12 19.25", "5 5.25 14 14"),
  x: stroke("M6 6L18 18 M18 6L6 18", "6 6 12 12"),
  minus: stroke("M5 12H19 M12 5 M12 19", "5 5 14 14"),
  square: stroke("M5 5H19V19H5Z", "5 5 14 14"),
  queue: stroke("M2.57 6.5A3.33 3.33 0 1 1 9.23 6.5A3.33 3.33 0 1 1 2.57 6.5 M11.6 6.5H21.4 M2.57 17.5A3.33 3.33 0 1 1 9.23 17.5A3.33 3.33 0 1 1 2.57 17.5 M11.6 17.5H21.4 M2 2 M22 22", "2 2 20 20"),
  trash: stroke("M4 7H20 M9 4H15 M7 7L8 21H16L17 7 M10 11V17 M14 11V17 M3.5 12.5 M20.5 12.5", "3.5 4 17 17"),
  sun: stroke("M12 8.2A3.8 3.8 0 1 0 12 15.8A3.8 3.8 0 1 0 12 8.2 M12 2.2V4.2 M12 19.8V21.8 M2.2 12H4.2 M19.8 12H21.8 M5.1 5.1L6.5 6.5 M17.5 17.5L18.9 18.9 M18.9 5.1L17.5 6.5 M6.5 17.5L5.1 18.9", "2.2 2.2 19.6 19.6"),
  archive: stroke("M4 5H20V9H4Z M6 9V19H18V9 M10 13H14 M12 4 M12 20", "4 4 16 16"),
  database: legacy(<><ellipse cx="12" cy="5" rx="9" ry="3" /><path d="M3 5v14a9 3 0 0 0 18 0V5" /><path d="M3 12a9 3 0 0 0 18 0" /></>),
  sliders: stroke("M3 7.5A3.5 3.5 0 1 0 10 7.5A3.5 3.5 0 1 0 3 7.5 M13 7.5H21 M3 16.5A3.5 3.5 0 1 0 10 16.5A3.5 3.5 0 1 0 3 16.5 M13 16.5H21 M2 2 M22 22", "2 2 20 20"),
  cpu: legacy(<><rect x="4" y="4" width="16" height="16" rx="2" /><rect x="9" y="9" width="6" height="6" /><path d="M9 2v2M15 2v2M9 20v2M15 20v2M2 9h2M2 15h2M20 9h2M20 15h2" /></>),
  tool: stroke("M7.5 5H16.5A3.5 3.5 0 0 1 20 8.5V15.5A3.5 3.5 0 0 1 16.5 19H7.5A3.5 3.5 0 0 1 4 15.5V8.5A3.5 3.5 0 0 1 7.5 5Z M7.5 9L10.5 12L7.5 15 M12 15H16.5", "4 5 16 14"),
  user: stroke("M12 3.2A8.8 8.8 0 1 0 12 20.8A8.8 8.8 0 1 0 12 3.2 M12 8A2.7 2.7 0 1 0 12 13.4A2.7 2.7 0 1 0 12 8 M6.6 18.6C7.6 16.3 9.6 15 12 15C14.4 15 16.4 16.3 17.4 18.6", "3.2 3.2 17.6 17.6"),
  sparkles: stroke("M12 2L13.5 8.5L20 10L13.5 11.5L12 18L10.5 11.5L4 10L10.5 8.5Z", "4 2 16 16"),
  keyboard: stroke("M5 6H19V18H5Z M8 12H16 M12 9V15 M5 5 M19 19", "5 5 14 14"),
  server: stroke("M4 4H20V9H4Z M4 15H20V20H4Z M7.5 6.5H7.7 M7.5 17.5H7.7", "4 4 16 16"),
  chart: legacy(<path d="M3 3v18h18" />),
  key: legacy(<><circle cx="7.5" cy="16.5" r="4.5" /><path d="m11 13.5 9-9" /><path d="M16 8l3 3" /></>),
  cloud: legacy(<path d="M17.5 19a4.5 4.5 0 0 0 0-9 6 6 0 0 0-11.6 1.6A4 4 0 0 0 6.5 19Z" />),
  globe: stroke("M12 3A9 9 0 1 0 12 21A9 9 0 1 0 12 3 M3 12H21 M12 3C15 6 15 18 12 21 M12 3C9 6 9 18 12 21", "3 3 18 18"),
  plug: legacy(<><path d="M12 22v-5" /><path d="M9 8V2M15 8V2" /><path d="M5 8h14v4a5 5 0 0 1-10 0Z" /></>),
  list: stroke("M4 6H7 M10 6H20 M4 12H7 M10 12H20 M4 18H7 M10 18H20 M12 4 M12 20", "4 4 16 16"),
  grid: stroke("M4 4H10V10H4Z M14 4H20V10H14Z M4 14H10V20H4Z M14 14H20V20H14Z", "4 4 16 16"),
  filter: stroke("M4 5H20L14 12V19H10V12Z M4 4 M20 20", "4 4 16 16", 1.35),
  filterLines: stroke("M4.5 7H19.5 M7 12H17 M9.5 17H14.5 M12 3.5 M12 20.5", "4.5 3.5 15.5 17", 1.2),
  switchOrders: stroke("M5 8.5H16 M13.5 6L16 8.5L13.5 11 M19 15.5H8 M10.5 13L8 15.5L10.5 18", "5 5 14 14", 1.4),
  image: stroke("M4 5H20V19H4Z M4 16L9 10L13 14L16 11L20 14 M8.5 9A1.2 1.2 0 1 0 8.51 9 M4 4 M20 20", "4 4 16 16", 1.3),
  doc: stroke("M7 3H13L19 9V19A2 2 0 0 1 17 21H7A2 2 0 0 1 5 19V5A2 2 0 0 1 7 3Z M13 3V9H19 M9 13H15 M9 16.5H15", "5 3 14 18", 1.3),
  sheet: stroke("M4 5H20V19H4Z M4 9.5H20 M12 9.5V19 M4 4 M20 20", "4 4 16 16", 1.3),
  slides: stroke("M3 5H21V17H3Z M10 8.5L15 11L10 13.5Z M8 21H16", "3 5 18 16", 1.3),
  pdf: stroke("M7 3H13L19 9V19A2 2 0 0 1 17 21H7A2 2 0 0 1 5 19V5A2 2 0 0 1 7 3Z M13 3V9H19 M9 14.5H15", "5 3 14 18", 1.3),
  calendarCheck: stroke("M6 3H18A2 2 0 0 1 20 5V19A2 2 0 0 1 18 21H6A2 2 0 0 1 4 19V5A2 2 0 0 1 6 3Z M4 10H20 M9 13.2L11.2 15.4L15.8 10.6 M9 1.8V5 M15 1.8V5 M3.8 3.8 M20.2 21.2", "0 0 24 24", 1.2),
  reviewEmpty: stroke("M6 3.1A2.3 2.3 0 1 0 6 7.7A2.3 2.3 0 1 0 6 3.1 M18 3.1A2.3 2.3 0 1 0 18 7.7A2.3 2.3 0 1 0 18 3.1 M6 7.7V16.3 M6 16.3A2.3 2.3 0 1 0 6 20.9A2.3 2.3 0 1 0 6 16.3 M18 7.7V14.5C18 16.7 16.3 18.5 14.1 18.5H8.3", "0 0 24 24", 1.5),
  terminal: stroke("M4 5H20V19H4Z M7 10L10 13L7 16 M12.5 16H17", "4 5 16 14"),
  tree: legacy(<><path d="M12 22v-7" /><path d="M9 15a8 8 0 0 1 6 0" /><circle cx="12" cy="5" r="2.2" /><circle cx="6" cy="9" r="2.2" /><circle cx="18" cy="9" r="2.2" /></>),
  download: stroke("M12 4V15 M7 10L12 15L17 10 M5 19H19 M4.5 4 M19.5 19", "4.5 4 15 15"),
  wrap: stroke("M4 6H20 M4 12H15L18 15 M4 18H20 M18 15H14", "4 4 16 14"),
  hero: {
    viewBox: "0 0 48 48",
    strokeWidth: 1.5,
    body: (
      <>
        <path d="M20.0,1.0 L22.0,1.0 L25.4,1.8 L29.2,4.4 L31.4,4.1 L35.3,4.4 L38.2,5.6 L40.0,6.9 L41.7,8.8 L43.3,11.7 L43.9,14.7 L43.6,18.8 L45.6,21.5 L46.7,24.3 L47.0,26.8 L46.7,29.9 L44.6,34.1 L42.2,36.5 L38.5,38.2 L36.3,42.4 L34.1,44.6 L29.9,46.7 L27.1,47.0 L24.3,46.7 L21.5,45.6 L18.8,43.6 L13.6,43.8 L11.4,43.1 L8.6,41.6 L6.4,39.4 L4.7,36.3 L4.1,33.1 L4.4,29.2 L2.9,27.3 L1.3,23.7 L1.0,21.2 L1.3,18.1 L3.4,13.9 L6.3,11.2 L9.5,9.8 L11.2,6.3 L13.9,3.4 L17.0,1.7 L19.8,1.2 Z" strokeWidth={1.5} />
        <path d="M13.5,17.5 L18,24 L13.5,30.5 M24.5,30.5 L35,30.5 M13.5 13.25 M35 34.75" strokeWidth={2.2} />
      </>
    ),
  },
  pin: stroke("M12 17V22 M9 10.76A2 2 0 0 1 7.89 12.55L6.11 13.45A2 2 0 0 0 5 15.24V16A1 1 0 0 0 6 17H18A1 1 0 0 0 19 16V15.24A2 2 0 0 0 17.89 13.45L16.11 12.55A2 2 0 0 1 15 10.76V7A1 1 0 0 1 16 6A2 2 0 0 0 16 2H8A2 2 0 0 0 8 6A1 1 0 0 1 9 7Z M2 2 M22 22", "2 2 20 20"),
  code: stroke("M9 6L3 12L9 18 M15 6L21 12L15 18 M3 3 M21 21", "3 3 18 18"),
  monitor: stroke("M4 3.5H20A1.5 1.5 0 0 1 21.5 5V15.5A1.5 1.5 0 0 1 20 17H4A1.5 1.5 0 0 1 2.5 15.5V5A1.5 1.5 0 0 1 4 3.5Z M2 20.5H22 M12 17V20.5 M2 2 M22 22", "2 2 20 20"),
  speaker: stroke("M4 9.5V14.5H7.8L12 18V6L7.8 9.5H4Z M14.8 9.3A3.6 3.6 0 0 1 14.8 14.7 M17.3 6.8A7 7 0 0 1 17.3 17.2", "4 6 18 12"),
  refresh: stroke("M19 12A7 7 0 1 1 16.5 6.5 M19 4V9H14 M4.57 4 M19.43 18.86", "4.57 4 14.86 14.86"),
  copy: stroke("M8 8H20V20H8Z M4 16V4H16", "4 4 16 16"),
  share: stroke("M12 15V4.3 M7.5 8.5L12 4L16.5 8.5 M4.8 13.2V18.7A1.7 1.7 0 0 0 6.5 20.4H17.5A1.7 1.7 0 0 0 19.2 18.7V13.2", "4.8 4 14.4 16.4"),
  thumbUp: legacy(<path d="M7 10v11H4a1 1 0 0 1-1-1v-9a1 1 0 0 1 1-1h3Zm0 0 4-8a2 2 0 0 1 3.6 1.4L14 9h5a2 2 0 0 1 2 2.3l-1.4 8A2 2 0 0 1 17.6 21H7" />),
  thumbDown: legacy(<path d="M17 14V3h3a1 1 0 0 1 1 1v9a1 1 0 0 1-1 1h-3Zm0 0-4 8a2 2 0 0 1-3.6-1.4L10 15H5a2 2 0 0 1-2-2.3l1.4-8A2 2 0 0 1 6.4 3H17" />),
};

export type IconName = keyof typeof P;

export default function Icon({ name, size = 16, strokeWidth }: { name: IconName; size?: number; strokeWidth?: number }) {
  const icon = P[name];
  return (
    <svg width={size} height={size} viewBox={icon.viewBox} fill="none" stroke="currentColor"
      strokeWidth={strokeWidth ?? icon.strokeWidth} strokeLinecap="round" strokeLinejoin="round"
      preserveAspectRatio="xMidYMid meet" overflow="visible"
      style={{ flex: "0 0 auto", display: "block" }} aria-hidden>
      {icon.body}
    </svg>
  );
}
