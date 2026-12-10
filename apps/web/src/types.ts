export type FillKind = "none" | "solid" | "hatch" | "gradient" | "radial";
export type DashKind = "solid" | "dashed" | "dotted" | "dashdot";
export type ArrowKind = "none" | "stealth" | "triangle" | "open" | "bar" | "circle";
export type StrokeDecoKind = "none" | "wave" | "spring" | "gluon";
export type ArcMode = "open" | "pie" | "chord";
export type BezierNodeMode = "corner" | "smooth" | "symmetric";
export type PathNodeEditMode = "sharp" | "corner" | "smooth" | "symmetric" | "auto";

export interface GradientStop {
  offset: number;
  color: string;
  opacity: number;
}

export type ToolId =
  | "select"
  | "node"
  | "pen"
  | "line"
  | "rect"
  | "ellipse"
  | "arc"
  | "spring"
  | "gluon"
  | "wave"
  | "text";

export interface ShapeStyle {
  fillKind: FillKind;
  fillColor: string;
  fillColor2: string;
  hatchAngle: number;
  hatchSpacing: number;
  gradAngle: number;
  gradCenterX: number;
  gradCenterY: number;
  gradFocalX: number;
  gradFocalY: number;
  gradRadius: number;
  gradStops: GradientStop[];
  strokeEnabled: boolean;
  strokeColor: string;
  strokeWidth: number;
  dash: DashKind;
  arrowStart: ArrowKind;
  arrowMid: ArrowKind;
  arrowEnd: ArrowKind;
  decoKind: StrokeDecoKind;
  decoCount: number;
  decoAmplitude: number;
  opacity: number;
}

export interface BezierPoint {
  x: number;
  y: number;
  inX: number;
  inY: number;
  outX: number;
  outY: number;
  mode: BezierNodeMode;
}

export interface PositionedGlyph {
  x: number;
  y: number;
  text: string;
  fontSize: number;
  role: "body" | "math";
  italic: boolean;
  bold: boolean;
  color: string | null;
}

export interface MathVectorPath {
  d: string;
  strokeWidth: number;
  fill: boolean;
  color: string | null;
}

export interface RichTextLayout {
  width: number;
  height: number;
  firstBaselineY: number;
  glyphs: PositionedGlyph[];
  paths: MathVectorPath[];
}

export interface ArrowPrimitive {
  d: string;
  filled: boolean;
  strokeWidth: number;
}

export interface BBox {
  minX: number;
  minY: number;
  maxX: number;
  maxY: number;
}

export interface NodeRenderData {
  closed: boolean;
  mainPath: string | null;
  arrows: ArrowPrimitive[];
  bbox: BBox;
  worldBbox: BBox;
  textLayout: RichTextLayout | null;
}

export interface SceneNode {
  id: number;
  name: string;
  layer: string;
  groupPath: number[];
  visible: boolean;
  locked: boolean;
  rotationDeg: number;
  style: ShapeStyle;
  kind: "rect" | "ellipse" | "arc" | "line" | "spring" | "wave" | "path" | "richtext";
  // Geometry parameters depending on kind
  x?: number;
  y?: number;
  w?: number;
  h?: number;
  rx?: number;
  ry?: number;
  cx?: number;
  cy?: number;
  r?: number;
  startDeg?: number;
  endDeg?: number;
  arcMode?: ArcMode;
  x1?: number;
  y1?: number;
  x2?: number;
  y2?: number;
  coils?: number;
  amplitude?: number;
  lead?: number;
  helical?: boolean;
  wavelengths?: number;
  curve?: number;
  points?: BezierPoint[];
  closed?: boolean;
  source?: string;
  fontSize?: number;
  color?: string;
  render: NodeRenderData;
}

export interface SnapGuide {
  kind: "line-x" | "line-y" | "point";
  x1: number;
  y1: number;
  x2: number;
  y2: number;
  label: string;
}

export type MathFontPreset = "cm" | "times";

export interface DocSettings {
  width: number;
  height: number;
  background: string;
  gridSize: number;
  showGrid: boolean;
  snapEnabled: boolean;
  latexPreamble: string;
  mathFont: MathFontPreset;
}

export type DisplayUnit = "mm" | "pt" | "px";

export interface ExportPrefs {
  autoCrop: boolean;
  cropMarginPt: number;
}

export interface CustomPart {
  id: string;
  name: string;
  nodes: Record<string, unknown>[];
  createdAt: number;
}

export interface SceneState {
  ok: boolean;
  canUndo: boolean;
  canRedo: boolean;
  selectedIds: number[];
  activeGroupId: number | null;
  groupNames: Record<string, string>;
  guides: SnapGuide[];
  doc: DocSettings;
  nodes: SceneNode[];
}
