##! Parses HTML as browsers do, and writes it.
##!
##! `parse` reads a document and `fragment` reads markup found inside an element. Both follow the parsing
##! rules of the HTML standard with scripting off, so any text gives a tree and there are no errors. A
##! `selectedcontent` element does not get the copy of the chosen option that a browser puts in it.
##! `escape` makes text safe to place in markup.
##!
##! The nodes of a document are in document order: the descendants of node `i` are the nodes after it
##! that come before `nodes[i].end`. Node 0 is the document. The content of a `template` element is its
##! children.
##!
##! This does not sanitize. A tree from an untrusted source still holds its scripts, event handlers
##! and `javascript:` addresses.

## What a node is.
export enum Kind {Document, Element, Text, Comment, Instruction, Doctype}

## The language that an element belongs to.
export enum Namespace {Html, Svg, MathMl}

## An attribute of an element, with its references decoded.
export type Attribute = {name: Str, value: Str}

## The comparison used by a selector attribute.
export enum AttributeOperator {Presence, Equal, Contains, Prefix, Word}

## An attribute predicate in a selector.
export type SelectorAttribute = {name: Str, operator: AttributeOperator, value: Str, case_insensitive: Bool}

## The tag, id, classes, and attributes an element must satisfy.
export type Selector = {tag: Str?, id: Str?, classes: List[Str], attributes: List[SelectorAttribute]}

## `name` is the tag of an element, the target of an instruction or the name of a doctype, and
## `text` is the content of a text, a comment or an instruction. A doctype keeps its identifiers as
## the attributes `public` and `system`. The parent of the document is -1.
export type Node = {
  kind: Kind,
  namespace: Namespace,
  name: Str,
  text: Str,
  attributes: List[Attribute],
  parent: Int,
  children: List[Int],
  end: Int,
}

## The nodes in document order, and whether the document is in quirks mode.
export type Tree = {nodes: List[Node], quirks: Bool}

enum TokenKind {StartTag, EndTag, Characters, Remark, Directive, Declaration, Eof}

# `flag` is the self-closing flag of a tag and the force-quirks flag of a doctype.
type Token = {kind: TokenKind, name: Str, text: Str, attributes: List[Attribute], flag: Bool, end: Int}

type Reference = {value: Str, end: Int}

type Number = {value: Int, end: Int}

type Place = {parent: Int, before: Int}

enum Mode {
  Initial,
  BeforeHtml,
  BeforeHead,
  InHead,
  InHeadNoscript,
  AfterHead,
  InBody,
  InTable,
  InCaption,
  InColumns,
  InTableBody,
  InRow,
  InCell,
  InTemplate,
  AfterBody,
  InFrameset,
  AfterFrameset,
  AfterAfterBody,
  AfterAfterFrameset,
}

# The tree under construction. The first nine lists have one entry for each node, and the links in
# them are -1 where there is no node. A tag is the name of an HTML element, or the name of another
# element after `svg ` or `math `, which no HTML name can hold. `active` is the list of active formatting elements.
type Builder = {
  kinds: List[Kind],
  tags: List[Str],
  texts: List[Str],
  attributes: List[List[Attribute]],
  parents: List[Int],
  firsts: List[Int],
  lasts: List[Int],
  nexts: List[Int],
  previous: List[Int],
  source: Str,
  at: Int,
  open: List[Int],
  active: List[Int],
  mode: Mode,
  templates: List[Mode],
  head: Int,
  form: Int,
  context: Str,
  frameset_ok: Bool,
  foster: Bool,
  quirks: Bool,
  skip_newline: Bool,
}

const MARKER = -1
# Elements nested deeper than this become siblings, as in browsers, so that a caller can recurse. It also limits
# the formatting elements that the parser opens again.
const DEPTH = 512

const TAB = 9
const LF = 10
const FF = 12
const CR = 13
const SPACE = 32
const BANG = 33
const QUOTE = 34
const HASH = 35
const APOSTROPHE = 39
const HYPHEN = 45
const SLASH = 47
const SEMICOLON = 59
const LESS = 60
const EQUALS = 61
const GREATER = 62
const QUESTION = 63
const REPLACEMENT = 65533
const LAST_SCALAR = 1114111

const FORMATTING = ["a", "b", "big", "code", "em", "font", "i", "nobr", "s", "small", "strike", "strong", "tt", "u"]
const HEADINGS = ["h1", "h2", "h3", "h4", "h5", "h6"]
const IMPLIED = ["dd", "dt", "li", "optgroup", "option", "p", "rb", "rp", "rt", "rtc"]
const IMPLIED_IN_TEMPLATE = [
  "dd", "dt", "li", "optgroup", "option", "p", "rb", "rp", "rt", "rtc", "caption", "colgroup",
  "tbody", "td", "tfoot", "th", "thead", "tr",
]
const VOID = ["area", "base", "basefont", "bgsound", "br", "col", "embed", "frame", "hr", "img", "input", "keygen", "link", "meta", "param", "source", "track", "wbr"]
const RAW_TEXT = ["iframe", "noembed", "noframes", "script", "style", "xmp"]
const TABLE_PARTS = ["table", "tbody", "tfoot", "thead", "tr"]
const TABLE_SCOPE = ["html", "table", "template"]
const TEXT_POINTS = ["math mi", "math mn", "math mo", "math ms", "math mtext"]
const HTML_POINTS = ["svg desc", "svg foreignObject", "svg title"]
const SCOPE = [
  "applet", "caption", "html", "marquee", "object", "select", "table", "td", "template", "th",
  "math annotation-xml", "math mi", "math mn", "math mo", "math ms", "math mtext", "svg desc",
  "svg foreignObject", "svg title",
]
# SCOPE and more.
const SPECIAL = [
  "applet", "caption", "html", "marquee", "object", "select", "table", "td", "template", "th",
  "math annotation-xml", "math mi", "math mn", "math mo", "math ms", "math mtext", "svg desc",
  "svg foreignObject", "svg title", "address", "area", "article", "aside", "base", "basefont",
  "bgsound", "blockquote", "body", "br", "button", "center", "col", "colgroup", "dd", "details",
  "dir", "div", "dl", "dt", "embed", "fieldset", "figcaption", "figure", "footer", "form", "frame",
  "frameset", "h1", "h2", "h3", "h4", "h5", "h6", "head", "header", "hgroup", "hr", "iframe", "img",
  "input", "keygen", "li", "link", "listing", "main", "menu", "meta", "nav", "noembed", "noframes",
  "noscript", "ol", "p", "param", "plaintext", "pre", "script", "search", "section", "source",
  "style", "summary", "tbody", "textarea", "tfoot", "thead", "title", "tr", "track", "ul", "wbr",
  "xmp",
]
# These start tags leave SVG and MathML.
const BREAKOUT = [
  "b", "big", "blockquote", "body", "br", "center", "code", "dd", "div", "dl", "dt", "em", "embed",
  "h1", "h2", "h3", "h4", "h5", "h6", "head", "hr", "i", "img", "li", "listing", "menu", "meta",
  "nobr", "ol", "p", "pre", "ruby", "s", "small", "span", "strong", "strike", "sub", "sup", "table",
  "tt", "u", "ul", "var",
]
const SVG_NAMES = [
  "altGlyph", "altGlyphDef", "altGlyphItem", "animateColor", "animateMotion", "animateTransform",
  "clipPath", "feBlend", "feColorMatrix", "feComponentTransfer", "feComposite", "feConvolveMatrix",
  "feDiffuseLighting", "feDisplacementMap", "feDistantLight", "feDropShadow", "feFlood", "feFuncA",
  "feFuncB", "feFuncG", "feFuncR", "feGaussianBlur", "feImage", "feMerge", "feMergeNode",
  "feMorphology", "feOffset", "fePointLight", "feSpecularLighting", "feSpotLight", "feTile",
  "feTurbulence", "foreignObject", "glyphRef", "linearGradient", "radialGradient", "textPath",
]
const SVG_ATTRIBUTES = [
  "attributeName", "attributeType", "baseFrequency", "baseProfile", "calcMode", "clipPathUnits",
  "diffuseConstant", "edgeMode", "filterUnits", "glyphRef", "gradientTransform", "gradientUnits",
  "kernelMatrix", "kernelUnitLength", "keyPoints", "keySplines", "keyTimes", "lengthAdjust",
  "limitingConeAngle", "markerHeight", "markerUnits", "markerWidth", "maskContentUnits",
  "maskUnits", "numOctaves", "pathLength", "patternContentUnits", "patternTransform",
  "patternUnits", "pointsAtX", "pointsAtY", "pointsAtZ", "preserveAlpha", "preserveAspectRatio",
  "primitiveUnits", "refX", "refY", "repeatCount", "repeatDur", "requiredExtensions",
  "requiredFeatures", "specularConstant", "specularExponent", "spreadMethod", "startOffset",
  "stdDeviation", "stitchTiles", "surfaceScale", "systemLanguage", "tableValues", "targetX",
  "targetY", "textLength", "viewBox", "viewTarget", "xChannelSelector", "yChannelSelector",
  "zoomAndPan",
]

const QUIRKS_IDS = ["-//w3o//dtd w3 html strict 3.0//en//", "-/w3c/dtd html 4.0 transitional/en", "html"]
const QUIRKS_PREFIXES = [
  "+//silmaril//dtd html pro v0r11 19970101//",
  "-//as//dtd html 3.0 aswedit + extensions//",
  "-//advasoft ltd//dtd html 3.0 aswedit + extensions//",
  "-//ietf//dtd html 2.0 level 1//",
  "-//ietf//dtd html 2.0 level 2//",
  "-//ietf//dtd html 2.0 strict level 1//",
  "-//ietf//dtd html 2.0 strict level 2//",
  "-//ietf//dtd html 2.0 strict//",
  "-//ietf//dtd html 2.0//",
  "-//ietf//dtd html 2.1e//",
  "-//ietf//dtd html 3.0//",
  "-//ietf//dtd html 3.2 final//",
  "-//ietf//dtd html 3.2//",
  "-//ietf//dtd html 3//",
  "-//ietf//dtd html level 0//",
  "-//ietf//dtd html level 1//",
  "-//ietf//dtd html level 2//",
  "-//ietf//dtd html level 3//",
  "-//ietf//dtd html strict level 0//",
  "-//ietf//dtd html strict level 1//",
  "-//ietf//dtd html strict level 2//",
  "-//ietf//dtd html strict level 3//",
  "-//ietf//dtd html strict//",
  "-//ietf//dtd html//",
  "-//metrius//dtd metrius presentational//",
  "-//microsoft//dtd internet explorer 2.0 html strict//",
  "-//microsoft//dtd internet explorer 2.0 html//",
  "-//microsoft//dtd internet explorer 2.0 tables//",
  "-//microsoft//dtd internet explorer 3.0 html strict//",
  "-//microsoft//dtd internet explorer 3.0 html//",
  "-//microsoft//dtd internet explorer 3.0 tables//",
  "-//netscape comm. corp.//dtd html//",
  "-//netscape comm. corp.//dtd strict html//",
  "-//o'reilly and associates//dtd html 2.0//",
  "-//o'reilly and associates//dtd html extended 1.0//",
  "-//o'reilly and associates//dtd html extended relaxed 1.0//",
  "-//sq//dtd html 2.0 hotmetal + extensions//",
  "-//softquad software//dtd hotmetal pro 6.0::19990601::extensions to html 4.0//",
  "-//softquad//dtd hotmetal pro 4.0::19971010::extensions to html 4.0//",
  "-//spyglass//dtd html 2.0 extended//",
  "-//sun microsystems corp.//dtd hotjava html//",
  "-//sun microsystems corp.//dtd hotjava strict html//",
  "-//w3c//dtd html 3 1995-03-24//",
  "-//w3c//dtd html 3.2 draft//",
  "-//w3c//dtd html 3.2 final//",
  "-//w3c//dtd html 3.2//",
  "-//w3c//dtd html 3.2s draft//",
  "-//w3c//dtd html 4.0 frameset//",
  "-//w3c//dtd html 4.0 transitional//",
  "-//w3c//dtd html experimental 19960712//",
  "-//w3c//dtd html experimental 970421//",
  "-//w3c//dtd w3 html//",
  "-//w3o//dtd w3 html 3.0//",
  "-//webtechs//dtd mozilla html 2.0//",
  "-//webtechs//dtd mozilla html//",
]
const FRAME_PREFIXES = ["-//w3c//dtd html 4.01 frameset//", "-//w3c//dtd html 4.01 transitional//"]

# The code points that the numeric references 128 to 159 stand for.
const WINDOWS_1252 = [
  8364, 129, 8218, 402, 8222, 8230, 8224, 8225, 710, 8240, 352, 8249, 338, 141, 381, 143,
  144, 8216, 8217, 8220, 8221, 8226, 8211, 8212, 732, 8482, 353, 8250, 339, 157, 382, 376,
]
# The longest name in ENTITIES, and the longest in BARE_ENTITIES, which work without a semicolon.
const ENTITY_LENGTH = 31
const BARE_LENGTH = 6
const BARE_ENTITIES = """
;AElig;AMP;Aacute;Acirc;Agrave;Aring;Atilde;Auml;COPY;Ccedil;ETH;Eacute;Ecirc;Egrave;Euml;GT;Iacute;
;Icirc;Igrave;Iuml;LT;Ntilde;Oacute;Ocirc;Ograve;Oslash;Otilde;Ouml;QUOT;REG;THORN;Uacute;Ucirc;
;Ugrave;Uuml;Yacute;aacute;acirc;acute;aelig;agrave;amp;aring;atilde;auml;brvbar;ccedil;cedil;cent;
;copy;curren;deg;divide;eacute;ecirc;egrave;eth;euml;frac12;frac14;frac34;gt;iacute;icirc;iexcl;
;igrave;iquest;iuml;laquo;lt;macr;micro;middot;nbsp;not;ntilde;oacute;ocirc;ograve;ordf;ordm;oslash;
;otilde;ouml;para;plusmn;pound;quot;raquo;reg;sect;shy;sup1;sup2;sup3;szlig;thorn;times;uacute;
;ucirc;ugrave;uml;uuml;yacute;yen;yuml;
"""
# Each named character reference with its code points in hexadecimal.
const ENTITIES = """
;AElig=C6;AMP=26;Aacute=C1;Abreve=102;Acirc=C2;Acy=410;Afr=1D504;Agrave=C0;Alpha=391;Amacr=100;
;And=2A53;Aogon=104;Aopf=1D538;ApplyFunction=2061;Aring=C5;Ascr=1D49C;Assign=2254;Atilde=C3;Auml=C4;
;Backslash=2216;Barv=2AE7;Barwed=2306;Bcy=411;Because=2235;Bernoullis=212C;Beta=392;Bfr=1D505;
;Bopf=1D539;Breve=2D8;Bscr=212C;Bumpeq=224E;CHcy=427;COPY=A9;Cacute=106;Cap=22D2;
;CapitalDifferentialD=2145;Cayleys=212D;Ccaron=10C;Ccedil=C7;Ccirc=108;Cconint=2230;Cdot=10A;
;Cedilla=B8;CenterDot=B7;Cfr=212D;Chi=3A7;CircleDot=2299;CircleMinus=2296;CirclePlus=2295;
;CircleTimes=2297;ClockwiseContourIntegral=2232;CloseCurlyDoubleQuote=201D;CloseCurlyQuote=2019;
;Colon=2237;Colone=2A74;Congruent=2261;Conint=222F;ContourIntegral=222E;Copf=2102;Coproduct=2210;
;CounterClockwiseContourIntegral=2233;Cross=2A2F;Cscr=1D49E;Cup=22D3;CupCap=224D;DD=2145;
;DDotrahd=2911;DJcy=402;DScy=405;DZcy=40F;Dagger=2021;Darr=21A1;Dashv=2AE4;Dcaron=10E;Dcy=414;
;Del=2207;Delta=394;Dfr=1D507;DiacriticalAcute=B4;DiacriticalDot=2D9;DiacriticalDoubleAcute=2DD;
;DiacriticalGrave=60;DiacriticalTilde=2DC;Diamond=22C4;DifferentialD=2146;Dopf=1D53B;Dot=A8;
;DotDot=20DC;DotEqual=2250;DoubleContourIntegral=222F;DoubleDot=A8;DoubleDownArrow=21D3;
;DoubleLeftArrow=21D0;DoubleLeftRightArrow=21D4;DoubleLeftTee=2AE4;DoubleLongLeftArrow=27F8;
;DoubleLongLeftRightArrow=27FA;DoubleLongRightArrow=27F9;DoubleRightArrow=21D2;DoubleRightTee=22A8;
;DoubleUpArrow=21D1;DoubleUpDownArrow=21D5;DoubleVerticalBar=2225;DownArrow=2193;DownArrowBar=2913;
;DownArrowUpArrow=21F5;DownBreve=311;DownLeftRightVector=2950;DownLeftTeeVector=295E;
;DownLeftVector=21BD;DownLeftVectorBar=2956;DownRightTeeVector=295F;DownRightVector=21C1;
;DownRightVectorBar=2957;DownTee=22A4;DownTeeArrow=21A7;Downarrow=21D3;Dscr=1D49F;Dstrok=110;
;ENG=14A;ETH=D0;Eacute=C9;Ecaron=11A;Ecirc=CA;Ecy=42D;Edot=116;Efr=1D508;Egrave=C8;Element=2208;
;Emacr=112;EmptySmallSquare=25FB;EmptyVerySmallSquare=25AB;Eogon=118;Eopf=1D53C;Epsilon=395;
;Equal=2A75;EqualTilde=2242;Equilibrium=21CC;Escr=2130;Esim=2A73;Eta=397;Euml=CB;Exists=2203;
;ExponentialE=2147;Fcy=424;Ffr=1D509;FilledSmallSquare=25FC;FilledVerySmallSquare=25AA;Fopf=1D53D;
;ForAll=2200;Fouriertrf=2131;Fscr=2131;GJcy=403;GT=3E;Gamma=393;Gammad=3DC;Gbreve=11E;Gcedil=122;
;Gcirc=11C;Gcy=413;Gdot=120;Gfr=1D50A;Gg=22D9;Gopf=1D53E;GreaterEqual=2265;GreaterEqualLess=22DB;
;GreaterFullEqual=2267;GreaterGreater=2AA2;GreaterLess=2277;GreaterSlantEqual=2A7E;
;GreaterTilde=2273;Gscr=1D4A2;Gt=226B;HARDcy=42A;Hacek=2C7;Hat=5E;Hcirc=124;Hfr=210C;
;HilbertSpace=210B;Hopf=210D;HorizontalLine=2500;Hscr=210B;Hstrok=126;HumpDownHump=224E;
;HumpEqual=224F;IEcy=415;IJlig=132;IOcy=401;Iacute=CD;Icirc=CE;Icy=418;Idot=130;Ifr=2111;Igrave=CC;
;Im=2111;Imacr=12A;ImaginaryI=2148;Implies=21D2;Int=222C;Integral=222B;Intersection=22C2;
;InvisibleComma=2063;InvisibleTimes=2062;Iogon=12E;Iopf=1D540;Iota=399;Iscr=2110;Itilde=128;
;Iukcy=406;Iuml=CF;Jcirc=134;Jcy=419;Jfr=1D50D;Jopf=1D541;Jscr=1D4A5;Jsercy=408;Jukcy=404;KHcy=425;
;KJcy=40C;Kappa=39A;Kcedil=136;Kcy=41A;Kfr=1D50E;Kopf=1D542;Kscr=1D4A6;LJcy=409;LT=3C;Lacute=139;
;Lambda=39B;Lang=27EA;Laplacetrf=2112;Larr=219E;Lcaron=13D;Lcedil=13B;Lcy=41B;LeftAngleBracket=27E8;
;LeftArrow=2190;LeftArrowBar=21E4;LeftArrowRightArrow=21C6;LeftCeiling=2308;LeftDoubleBracket=27E6;
;LeftDownTeeVector=2961;LeftDownVector=21C3;LeftDownVectorBar=2959;LeftFloor=230A;
;LeftRightArrow=2194;LeftRightVector=294E;LeftTee=22A3;LeftTeeArrow=21A4;LeftTeeVector=295A;
;LeftTriangle=22B2;LeftTriangleBar=29CF;LeftTriangleEqual=22B4;LeftUpDownVector=2951;
;LeftUpTeeVector=2960;LeftUpVector=21BF;LeftUpVectorBar=2958;LeftVector=21BC;LeftVectorBar=2952;
;Leftarrow=21D0;Leftrightarrow=21D4;LessEqualGreater=22DA;LessFullEqual=2266;LessGreater=2276;
;LessLess=2AA1;LessSlantEqual=2A7D;LessTilde=2272;Lfr=1D50F;Ll=22D8;Lleftarrow=21DA;Lmidot=13F;
;LongLeftArrow=27F5;LongLeftRightArrow=27F7;LongRightArrow=27F6;Longleftarrow=27F8;
;Longleftrightarrow=27FA;Longrightarrow=27F9;Lopf=1D543;LowerLeftArrow=2199;LowerRightArrow=2198;
;Lscr=2112;Lsh=21B0;Lstrok=141;Lt=226A;Map=2905;Mcy=41C;MediumSpace=205F;Mellintrf=2133;Mfr=1D510;
;MinusPlus=2213;Mopf=1D544;Mscr=2133;Mu=39C;NJcy=40A;Nacute=143;Ncaron=147;Ncedil=145;Ncy=41D;
;NegativeMediumSpace=200B;NegativeThickSpace=200B;NegativeThinSpace=200B;NegativeVeryThinSpace=200B;
;NestedGreaterGreater=226B;NestedLessLess=226A;NewLine=A;Nfr=1D511;NoBreak=2060;NonBreakingSpace=A0;
;Nopf=2115;Not=2AEC;NotCongruent=2262;NotCupCap=226D;NotDoubleVerticalBar=2226;NotElement=2209;
;NotEqual=2260;NotEqualTilde=2242,338;NotExists=2204;NotGreater=226F;NotGreaterEqual=2271;
;NotGreaterFullEqual=2267,338;NotGreaterGreater=226B,338;NotGreaterLess=2279;
;NotGreaterSlantEqual=2A7E,338;NotGreaterTilde=2275;NotHumpDownHump=224E,338;NotHumpEqual=224F,338;
;NotLeftTriangle=22EA;NotLeftTriangleBar=29CF,338;NotLeftTriangleEqual=22EC;NotLess=226E;
;NotLessEqual=2270;NotLessGreater=2278;NotLessLess=226A,338;NotLessSlantEqual=2A7D,338;
;NotLessTilde=2274;NotNestedGreaterGreater=2AA2,338;NotNestedLessLess=2AA1,338;NotPrecedes=2280;
;NotPrecedesEqual=2AAF,338;NotPrecedesSlantEqual=22E0;NotReverseElement=220C;NotRightTriangle=22EB;
;NotRightTriangleBar=29D0,338;NotRightTriangleEqual=22ED;NotSquareSubset=228F,338;
;NotSquareSubsetEqual=22E2;NotSquareSuperset=2290,338;NotSquareSupersetEqual=22E3;
;NotSubset=2282,20D2;NotSubsetEqual=2288;NotSucceeds=2281;NotSucceedsEqual=2AB0,338;
;NotSucceedsSlantEqual=22E1;NotSucceedsTilde=227F,338;NotSuperset=2283,20D2;NotSupersetEqual=2289;
;NotTilde=2241;NotTildeEqual=2244;NotTildeFullEqual=2247;NotTildeTilde=2249;NotVerticalBar=2224;
;Nscr=1D4A9;Ntilde=D1;Nu=39D;OElig=152;Oacute=D3;Ocirc=D4;Ocy=41E;Odblac=150;Ofr=1D512;Ograve=D2;
;Omacr=14C;Omega=3A9;Omicron=39F;Oopf=1D546;OpenCurlyDoubleQuote=201C;OpenCurlyQuote=2018;Or=2A54;
;Oscr=1D4AA;Oslash=D8;Otilde=D5;Otimes=2A37;Ouml=D6;OverBar=203E;OverBrace=23DE;OverBracket=23B4;
;OverParenthesis=23DC;PartialD=2202;Pcy=41F;Pfr=1D513;Phi=3A6;Pi=3A0;PlusMinus=B1;
;Poincareplane=210C;Popf=2119;Pr=2ABB;Precedes=227A;PrecedesEqual=2AAF;PrecedesSlantEqual=227C;
;PrecedesTilde=227E;Prime=2033;Product=220F;Proportion=2237;Proportional=221D;Pscr=1D4AB;Psi=3A8;
;QUOT=22;Qfr=1D514;Qopf=211A;Qscr=1D4AC;RBarr=2910;REG=AE;Racute=154;Rang=27EB;Rarr=21A0;
;Rarrtl=2916;Rcaron=158;Rcedil=156;Rcy=420;Re=211C;ReverseElement=220B;ReverseEquilibrium=21CB;
;ReverseUpEquilibrium=296F;Rfr=211C;Rho=3A1;RightAngleBracket=27E9;RightArrow=2192;
;RightArrowBar=21E5;RightArrowLeftArrow=21C4;RightCeiling=2309;RightDoubleBracket=27E7;
;RightDownTeeVector=295D;RightDownVector=21C2;RightDownVectorBar=2955;RightFloor=230B;RightTee=22A2;
;RightTeeArrow=21A6;RightTeeVector=295B;RightTriangle=22B3;RightTriangleBar=29D0;
;RightTriangleEqual=22B5;RightUpDownVector=294F;RightUpTeeVector=295C;RightUpVector=21BE;
;RightUpVectorBar=2954;RightVector=21C0;RightVectorBar=2953;Rightarrow=21D2;Ropf=211D;
;RoundImplies=2970;Rrightarrow=21DB;Rscr=211B;Rsh=21B1;RuleDelayed=29F4;SHCHcy=429;SHcy=428;
;SOFTcy=42C;Sacute=15A;Sc=2ABC;Scaron=160;Scedil=15E;Scirc=15C;Scy=421;Sfr=1D516;
;ShortDownArrow=2193;ShortLeftArrow=2190;ShortRightArrow=2192;ShortUpArrow=2191;Sigma=3A3;
;SmallCircle=2218;Sopf=1D54A;Sqrt=221A;Square=25A1;SquareIntersection=2293;SquareSubset=228F;
;SquareSubsetEqual=2291;SquareSuperset=2290;SquareSupersetEqual=2292;SquareUnion=2294;Sscr=1D4AE;
;Star=22C6;Sub=22D0;Subset=22D0;SubsetEqual=2286;Succeeds=227B;SucceedsEqual=2AB0;
;SucceedsSlantEqual=227D;SucceedsTilde=227F;SuchThat=220B;Sum=2211;Sup=22D1;Superset=2283;
;SupersetEqual=2287;Supset=22D1;THORN=DE;TRADE=2122;TSHcy=40B;TScy=426;Tab=9;Tau=3A4;Tcaron=164;
;Tcedil=162;Tcy=422;Tfr=1D517;Therefore=2234;Theta=398;ThickSpace=205F,200A;ThinSpace=2009;
;Tilde=223C;TildeEqual=2243;TildeFullEqual=2245;TildeTilde=2248;Topf=1D54B;TripleDot=20DB;
;Tscr=1D4AF;Tstrok=166;Uacute=DA;Uarr=219F;Uarrocir=2949;Ubrcy=40E;Ubreve=16C;Ucirc=DB;Ucy=423;
;Udblac=170;Ufr=1D518;Ugrave=D9;Umacr=16A;UnderBar=5F;UnderBrace=23DF;UnderBracket=23B5;
;UnderParenthesis=23DD;Union=22C3;UnionPlus=228E;Uogon=172;Uopf=1D54C;UpArrow=2191;UpArrowBar=2912;
;UpArrowDownArrow=21C5;UpDownArrow=2195;UpEquilibrium=296E;UpTee=22A5;UpTeeArrow=21A5;Uparrow=21D1;
;Updownarrow=21D5;UpperLeftArrow=2196;UpperRightArrow=2197;Upsi=3D2;Upsilon=3A5;Uring=16E;
;Uscr=1D4B0;Utilde=168;Uuml=DC;VDash=22AB;Vbar=2AEB;Vcy=412;Vdash=22A9;Vdashl=2AE6;Vee=22C1;
;Verbar=2016;Vert=2016;VerticalBar=2223;VerticalLine=7C;VerticalSeparator=2758;VerticalTilde=2240;
;VeryThinSpace=200A;Vfr=1D519;Vopf=1D54D;Vscr=1D4B1;Vvdash=22AA;Wcirc=174;Wedge=22C0;Wfr=1D51A;
;Wopf=1D54E;Wscr=1D4B2;Xfr=1D51B;Xi=39E;Xopf=1D54F;Xscr=1D4B3;YAcy=42F;YIcy=407;YUcy=42E;Yacute=DD;
;Ycirc=176;Ycy=42B;Yfr=1D51C;Yopf=1D550;Yscr=1D4B4;Yuml=178;ZHcy=416;Zacute=179;Zcaron=17D;Zcy=417;
;Zdot=17B;ZeroWidthSpace=200B;Zeta=396;Zfr=2128;Zopf=2124;Zscr=1D4B5;aacute=E1;abreve=103;ac=223E;
;acE=223E,333;acd=223F;acirc=E2;acute=B4;acy=430;aelig=E6;af=2061;afr=1D51E;agrave=E0;alefsym=2135;
;aleph=2135;alpha=3B1;amacr=101;amalg=2A3F;amp=26;and=2227;andand=2A55;andd=2A5C;andslope=2A58;
;andv=2A5A;ang=2220;ange=29A4;angle=2220;angmsd=2221;angmsdaa=29A8;angmsdab=29A9;angmsdac=29AA;
;angmsdad=29AB;angmsdae=29AC;angmsdaf=29AD;angmsdag=29AE;angmsdah=29AF;angrt=221F;angrtvb=22BE;
;angrtvbd=299D;angsph=2222;angst=C5;angzarr=237C;aogon=105;aopf=1D552;ap=2248;apE=2A70;apacir=2A6F;
;ape=224A;apid=224B;apos=27;approx=2248;approxeq=224A;aring=E5;ascr=1D4B6;ast=2A;asymp=2248;
;asympeq=224D;atilde=E3;auml=E4;awconint=2233;awint=2A11;bNot=2AED;backcong=224C;backepsilon=3F6;
;backprime=2035;backsim=223D;backsimeq=22CD;barvee=22BD;barwed=2305;barwedge=2305;bbrk=23B5;
;bbrktbrk=23B6;bcong=224C;bcy=431;bdquo=201E;becaus=2235;because=2235;bemptyv=29B0;bepsi=3F6;
;bernou=212C;beta=3B2;beth=2136;between=226C;bfr=1D51F;bigcap=22C2;bigcirc=25EF;bigcup=22C3;
;bigodot=2A00;bigoplus=2A01;bigotimes=2A02;bigsqcup=2A06;bigstar=2605;bigtriangledown=25BD;
;bigtriangleup=25B3;biguplus=2A04;bigvee=22C1;bigwedge=22C0;bkarow=290D;blacklozenge=29EB;
;blacksquare=25AA;blacktriangle=25B4;blacktriangledown=25BE;blacktriangleleft=25C2;
;blacktriangleright=25B8;blank=2423;blk12=2592;blk14=2591;blk34=2593;block=2588;bne=3D,20E5;
;bnequiv=2261,20E5;bnot=2310;bopf=1D553;bot=22A5;bottom=22A5;bowtie=22C8;boxDL=2557;boxDR=2554;
;boxDl=2556;boxDr=2553;boxH=2550;boxHD=2566;boxHU=2569;boxHd=2564;boxHu=2567;boxUL=255D;boxUR=255A;
;boxUl=255C;boxUr=2559;boxV=2551;boxVH=256C;boxVL=2563;boxVR=2560;boxVh=256B;boxVl=2562;boxVr=255F;
;boxbox=29C9;boxdL=2555;boxdR=2552;boxdl=2510;boxdr=250C;boxh=2500;boxhD=2565;boxhU=2568;boxhd=252C;
;boxhu=2534;boxminus=229F;boxplus=229E;boxtimes=22A0;boxuL=255B;boxuR=2558;boxul=2518;boxur=2514;
;boxv=2502;boxvH=256A;boxvL=2561;boxvR=255E;boxvh=253C;boxvl=2524;boxvr=251C;bprime=2035;breve=2D8;
;brvbar=A6;bscr=1D4B7;bsemi=204F;bsim=223D;bsime=22CD;bsol=5C;bsolb=29C5;bsolhsub=27C8;bull=2022;
;bullet=2022;bump=224E;bumpE=2AAE;bumpe=224F;bumpeq=224F;cacute=107;cap=2229;capand=2A44;
;capbrcup=2A49;capcap=2A4B;capcup=2A47;capdot=2A40;caps=2229,FE00;caret=2041;caron=2C7;ccaps=2A4D;
;ccaron=10D;ccedil=E7;ccirc=109;ccups=2A4C;ccupssm=2A50;cdot=10B;cedil=B8;cemptyv=29B2;cent=A2;
;centerdot=B7;cfr=1D520;chcy=447;check=2713;checkmark=2713;chi=3C7;cir=25CB;cirE=29C3;circ=2C6;
;circeq=2257;circlearrowleft=21BA;circlearrowright=21BB;circledR=AE;circledS=24C8;circledast=229B;
;circledcirc=229A;circleddash=229D;cire=2257;cirfnint=2A10;cirmid=2AEF;cirscir=29C2;clubs=2663;
;clubsuit=2663;colon=3A;colone=2254;coloneq=2254;comma=2C;commat=40;comp=2201;compfn=2218;
;complement=2201;complexes=2102;cong=2245;congdot=2A6D;conint=222E;copf=1D554;coprod=2210;copy=A9;
;copysr=2117;crarr=21B5;cross=2717;cscr=1D4B8;csub=2ACF;csube=2AD1;csup=2AD0;csupe=2AD2;ctdot=22EF;
;cudarrl=2938;cudarrr=2935;cuepr=22DE;cuesc=22DF;cularr=21B6;cularrp=293D;cup=222A;cupbrcap=2A48;
;cupcap=2A46;cupcup=2A4A;cupdot=228D;cupor=2A45;cups=222A,FE00;curarr=21B7;curarrm=293C;
;curlyeqprec=22DE;curlyeqsucc=22DF;curlyvee=22CE;curlywedge=22CF;curren=A4;curvearrowleft=21B6;
;curvearrowright=21B7;cuvee=22CE;cuwed=22CF;cwconint=2232;cwint=2231;cylcty=232D;dArr=21D3;
;dHar=2965;dagger=2020;daleth=2138;darr=2193;dash=2010;dashv=22A3;dbkarow=290F;dblac=2DD;dcaron=10F;
;dcy=434;dd=2146;ddagger=2021;ddarr=21CA;ddotseq=2A77;deg=B0;delta=3B4;demptyv=29B1;dfisht=297F;
;dfr=1D521;dharl=21C3;dharr=21C2;diam=22C4;diamond=22C4;diamondsuit=2666;diams=2666;die=A8;
;digamma=3DD;disin=22F2;div=F7;divide=F7;divideontimes=22C7;divonx=22C7;djcy=452;dlcorn=231E;
;dlcrop=230D;dollar=24;dopf=1D555;dot=2D9;doteq=2250;doteqdot=2251;dotminus=2238;dotplus=2214;
;dotsquare=22A1;doublebarwedge=2306;downarrow=2193;downdownarrows=21CA;downharpoonleft=21C3;
;downharpoonright=21C2;drbkarow=2910;drcorn=231F;drcrop=230C;dscr=1D4B9;dscy=455;dsol=29F6;
;dstrok=111;dtdot=22F1;dtri=25BF;dtrif=25BE;duarr=21F5;duhar=296F;dwangle=29A6;dzcy=45F;
;dzigrarr=27FF;eDDot=2A77;eDot=2251;eacute=E9;easter=2A6E;ecaron=11B;ecir=2256;ecirc=EA;ecolon=2255;
;ecy=44D;edot=117;ee=2147;efDot=2252;efr=1D522;eg=2A9A;egrave=E8;egs=2A96;egsdot=2A98;el=2A99;
;elinters=23E7;ell=2113;els=2A95;elsdot=2A97;emacr=113;empty=2205;emptyset=2205;emptyv=2205;
;emsp=2003;emsp13=2004;emsp14=2005;eng=14B;ensp=2002;eogon=119;eopf=1D556;epar=22D5;eparsl=29E3;
;eplus=2A71;epsi=3B5;epsilon=3B5;epsiv=3F5;eqcirc=2256;eqcolon=2255;eqsim=2242;eqslantgtr=2A96;
;eqslantless=2A95;equals=3D;equest=225F;equiv=2261;equivDD=2A78;eqvparsl=29E5;erDot=2253;erarr=2971;
;escr=212F;esdot=2250;esim=2242;eta=3B7;eth=F0;euml=EB;euro=20AC;excl=21;exist=2203;
;expectation=2130;exponentiale=2147;fallingdotseq=2252;fcy=444;female=2640;ffilig=FB03;fflig=FB00;
;ffllig=FB04;ffr=1D523;filig=FB01;fjlig=66,6A;flat=266D;fllig=FB02;fltns=25B1;fnof=192;fopf=1D557;
;forall=2200;fork=22D4;forkv=2AD9;fpartint=2A0D;frac12=BD;frac13=2153;frac14=BC;frac15=2155;
;frac16=2159;frac18=215B;frac23=2154;frac25=2156;frac34=BE;frac35=2157;frac38=215C;frac45=2158;
;frac56=215A;frac58=215D;frac78=215E;frasl=2044;frown=2322;fscr=1D4BB;gE=2267;gEl=2A8C;gacute=1F5;
;gamma=3B3;gammad=3DD;gap=2A86;gbreve=11F;gcirc=11D;gcy=433;gdot=121;ge=2265;gel=22DB;geq=2265;
;geqq=2267;geqslant=2A7E;ges=2A7E;gescc=2AA9;gesdot=2A80;gesdoto=2A82;gesdotol=2A84;gesl=22DB,FE00;
;gesles=2A94;gfr=1D524;gg=226B;ggg=22D9;gimel=2137;gjcy=453;gl=2277;glE=2A92;gla=2AA5;glj=2AA4;
;gnE=2269;gnap=2A8A;gnapprox=2A8A;gne=2A88;gneq=2A88;gneqq=2269;gnsim=22E7;gopf=1D558;grave=60;
;gscr=210A;gsim=2273;gsime=2A8E;gsiml=2A90;gt=3E;gtcc=2AA7;gtcir=2A7A;gtdot=22D7;gtlPar=2995;
;gtquest=2A7C;gtrapprox=2A86;gtrarr=2978;gtrdot=22D7;gtreqless=22DB;gtreqqless=2A8C;gtrless=2277;
;gtrsim=2273;gvertneqq=2269,FE00;gvnE=2269,FE00;hArr=21D4;hairsp=200A;half=BD;hamilt=210B;
;hardcy=44A;harr=2194;harrcir=2948;harrw=21AD;hbar=210F;hcirc=125;hearts=2665;heartsuit=2665;
;hellip=2026;hercon=22B9;hfr=1D525;hksearow=2925;hkswarow=2926;hoarr=21FF;homtht=223B;
;hookleftarrow=21A9;hookrightarrow=21AA;hopf=1D559;horbar=2015;hscr=1D4BD;hslash=210F;hstrok=127;
;hybull=2043;hyphen=2010;iacute=ED;ic=2063;icirc=EE;icy=438;iecy=435;iexcl=A1;iff=21D4;ifr=1D526;
;igrave=EC;ii=2148;iiiint=2A0C;iiint=222D;iinfin=29DC;iiota=2129;ijlig=133;imacr=12B;image=2111;
;imagline=2110;imagpart=2111;imath=131;imof=22B7;imped=1B5;in=2208;incare=2105;infin=221E;
;infintie=29DD;inodot=131;int=222B;intcal=22BA;integers=2124;intercal=22BA;intlarhk=2A17;
;intprod=2A3C;iocy=451;iogon=12F;iopf=1D55A;iota=3B9;iprod=2A3C;iquest=BF;iscr=1D4BE;isin=2208;
;isinE=22F9;isindot=22F5;isins=22F4;isinsv=22F3;isinv=2208;it=2062;itilde=129;iukcy=456;iuml=EF;
;jcirc=135;jcy=439;jfr=1D527;jmath=237;jopf=1D55B;jscr=1D4BF;jsercy=458;jukcy=454;kappa=3BA;
;kappav=3F0;kcedil=137;kcy=43A;kfr=1D528;kgreen=138;khcy=445;kjcy=45C;kopf=1D55C;kscr=1D4C0;
;lAarr=21DA;lArr=21D0;lAtail=291B;lBarr=290E;lE=2266;lEg=2A8B;lHar=2962;lacute=13A;laemptyv=29B4;
;lagran=2112;lambda=3BB;lang=27E8;langd=2991;langle=27E8;lap=2A85;laquo=AB;larr=2190;larrb=21E4;
;larrbfs=291F;larrfs=291D;larrhk=21A9;larrlp=21AB;larrpl=2939;larrsim=2973;larrtl=21A2;lat=2AAB;
;latail=2919;late=2AAD;lates=2AAD,FE00;lbarr=290C;lbbrk=2772;lbrace=7B;lbrack=5B;lbrke=298B;
;lbrksld=298F;lbrkslu=298D;lcaron=13E;lcedil=13C;lceil=2308;lcub=7B;lcy=43B;ldca=2936;ldquo=201C;
;ldquor=201E;ldrdhar=2967;ldrushar=294B;ldsh=21B2;le=2264;leftarrow=2190;leftarrowtail=21A2;
;leftharpoondown=21BD;leftharpoonup=21BC;leftleftarrows=21C7;leftrightarrow=2194;
;leftrightarrows=21C6;leftrightharpoons=21CB;leftrightsquigarrow=21AD;leftthreetimes=22CB;leg=22DA;
;leq=2264;leqq=2266;leqslant=2A7D;les=2A7D;lescc=2AA8;lesdot=2A7F;lesdoto=2A81;lesdotor=2A83;
;lesg=22DA,FE00;lesges=2A93;lessapprox=2A85;lessdot=22D6;lesseqgtr=22DA;lesseqqgtr=2A8B;
;lessgtr=2276;lesssim=2272;lfisht=297C;lfloor=230A;lfr=1D529;lg=2276;lgE=2A91;lhard=21BD;lharu=21BC;
;lharul=296A;lhblk=2584;ljcy=459;ll=226A;llarr=21C7;llcorner=231E;llhard=296B;lltri=25FA;lmidot=140;
;lmoust=23B0;lmoustache=23B0;lnE=2268;lnap=2A89;lnapprox=2A89;lne=2A87;lneq=2A87;lneqq=2268;
;lnsim=22E6;loang=27EC;loarr=21FD;lobrk=27E6;longleftarrow=27F5;longleftrightarrow=27F7;
;longmapsto=27FC;longrightarrow=27F6;looparrowleft=21AB;looparrowright=21AC;lopar=2985;lopf=1D55D;
;loplus=2A2D;lotimes=2A34;lowast=2217;lowbar=5F;loz=25CA;lozenge=25CA;lozf=29EB;lpar=28;lparlt=2993;
;lrarr=21C6;lrcorner=231F;lrhar=21CB;lrhard=296D;lrm=200E;lrtri=22BF;lsaquo=2039;lscr=1D4C1;
;lsh=21B0;lsim=2272;lsime=2A8D;lsimg=2A8F;lsqb=5B;lsquo=2018;lsquor=201A;lstrok=142;lt=3C;ltcc=2AA6;
;ltcir=2A79;ltdot=22D6;lthree=22CB;ltimes=22C9;ltlarr=2976;ltquest=2A7B;ltrPar=2996;ltri=25C3;
;ltrie=22B4;ltrif=25C2;lurdshar=294A;luruhar=2966;lvertneqq=2268,FE00;lvnE=2268,FE00;mDDot=223A;
;macr=AF;male=2642;malt=2720;maltese=2720;map=21A6;mapsto=21A6;mapstodown=21A7;mapstoleft=21A4;
;mapstoup=21A5;marker=25AE;mcomma=2A29;mcy=43C;mdash=2014;measuredangle=2221;mfr=1D52A;mho=2127;
;micro=B5;mid=2223;midast=2A;midcir=2AF0;middot=B7;minus=2212;minusb=229F;minusd=2238;minusdu=2A2A;
;mlcp=2ADB;mldr=2026;mnplus=2213;models=22A7;mopf=1D55E;mp=2213;mscr=1D4C2;mstpos=223E;mu=3BC;
;multimap=22B8;mumap=22B8;nGg=22D9,338;nGt=226B,20D2;nGtv=226B,338;nLeftarrow=21CD;
;nLeftrightarrow=21CE;nLl=22D8,338;nLt=226A,20D2;nLtv=226A,338;nRightarrow=21CF;nVDash=22AF;
;nVdash=22AE;nabla=2207;nacute=144;nang=2220,20D2;nap=2249;napE=2A70,338;napid=224B,338;napos=149;
;napprox=2249;natur=266E;natural=266E;naturals=2115;nbsp=A0;nbump=224E,338;nbumpe=224F,338;
;ncap=2A43;ncaron=148;ncedil=146;ncong=2247;ncongdot=2A6D,338;ncup=2A42;ncy=43D;ndash=2013;ne=2260;
;neArr=21D7;nearhk=2924;nearr=2197;nearrow=2197;nedot=2250,338;nequiv=2262;nesear=2928;
;nesim=2242,338;nexist=2204;nexists=2204;nfr=1D52B;ngE=2267,338;nge=2271;ngeq=2271;ngeqq=2267,338;
;ngeqslant=2A7E,338;nges=2A7E,338;ngsim=2275;ngt=226F;ngtr=226F;nhArr=21CE;nharr=21AE;nhpar=2AF2;
;ni=220B;nis=22FC;nisd=22FA;niv=220B;njcy=45A;nlArr=21CD;nlE=2266,338;nlarr=219A;nldr=2025;nle=2270;
;nleftarrow=219A;nleftrightarrow=21AE;nleq=2270;nleqq=2266,338;nleqslant=2A7D,338;nles=2A7D,338;
;nless=226E;nlsim=2274;nlt=226E;nltri=22EA;nltrie=22EC;nmid=2224;nopf=1D55F;not=AC;notin=2209;
;notinE=22F9,338;notindot=22F5,338;notinva=2209;notinvb=22F7;notinvc=22F6;notni=220C;notniva=220C;
;notnivb=22FE;notnivc=22FD;npar=2226;nparallel=2226;nparsl=2AFD,20E5;npart=2202,338;npolint=2A14;
;npr=2280;nprcue=22E0;npre=2AAF,338;nprec=2280;npreceq=2AAF,338;nrArr=21CF;nrarr=219B;
;nrarrc=2933,338;nrarrw=219D,338;nrightarrow=219B;nrtri=22EB;nrtrie=22ED;nsc=2281;nsccue=22E1;
;nsce=2AB0,338;nscr=1D4C3;nshortmid=2224;nshortparallel=2226;nsim=2241;nsime=2244;nsimeq=2244;
;nsmid=2224;nspar=2226;nsqsube=22E2;nsqsupe=22E3;nsub=2284;nsubE=2AC5,338;nsube=2288;
;nsubset=2282,20D2;nsubseteq=2288;nsubseteqq=2AC5,338;nsucc=2281;nsucceq=2AB0,338;nsup=2285;
;nsupE=2AC6,338;nsupe=2289;nsupset=2283,20D2;nsupseteq=2289;nsupseteqq=2AC6,338;ntgl=2279;ntilde=F1;
;ntlg=2278;ntriangleleft=22EA;ntrianglelefteq=22EC;ntriangleright=22EB;ntrianglerighteq=22ED;nu=3BD;
;num=23;numero=2116;numsp=2007;nvDash=22AD;nvHarr=2904;nvap=224D,20D2;nvdash=22AC;nvge=2265,20D2;
;nvgt=3E,20D2;nvinfin=29DE;nvlArr=2902;nvle=2264,20D2;nvlt=3C,20D2;nvltrie=22B4,20D2;nvrArr=2903;
;nvrtrie=22B5,20D2;nvsim=223C,20D2;nwArr=21D6;nwarhk=2923;nwarr=2196;nwarrow=2196;nwnear=2927;
;oS=24C8;oacute=F3;oast=229B;ocir=229A;ocirc=F4;ocy=43E;odash=229D;odblac=151;odiv=2A38;odot=2299;
;odsold=29BC;oelig=153;ofcir=29BF;ofr=1D52C;ogon=2DB;ograve=F2;ogt=29C1;ohbar=29B5;ohm=3A9;
;oint=222E;olarr=21BA;olcir=29BE;olcross=29BB;oline=203E;olt=29C0;omacr=14D;omega=3C9;omicron=3BF;
;omid=29B6;ominus=2296;oopf=1D560;opar=29B7;operp=29B9;oplus=2295;or=2228;orarr=21BB;ord=2A5D;
;order=2134;orderof=2134;ordf=AA;ordm=BA;origof=22B6;oror=2A56;orslope=2A57;orv=2A5B;oscr=2134;
;oslash=F8;osol=2298;otilde=F5;otimes=2297;otimesas=2A36;ouml=F6;ovbar=233D;par=2225;para=B6;
;parallel=2225;parsim=2AF3;parsl=2AFD;part=2202;pcy=43F;percnt=25;period=2E;permil=2030;perp=22A5;
;pertenk=2031;pfr=1D52D;phi=3C6;phiv=3D5;phmmat=2133;phone=260E;pi=3C0;pitchfork=22D4;piv=3D6;
;planck=210F;planckh=210E;plankv=210F;plus=2B;plusacir=2A23;plusb=229E;pluscir=2A22;plusdo=2214;
;plusdu=2A25;pluse=2A72;plusmn=B1;plussim=2A26;plustwo=2A27;pm=B1;pointint=2A15;popf=1D561;pound=A3;
;pr=227A;prE=2AB3;prap=2AB7;prcue=227C;pre=2AAF;prec=227A;precapprox=2AB7;preccurlyeq=227C;
;preceq=2AAF;precnapprox=2AB9;precneqq=2AB5;precnsim=22E8;precsim=227E;prime=2032;primes=2119;
;prnE=2AB5;prnap=2AB9;prnsim=22E8;prod=220F;profalar=232E;profline=2312;profsurf=2313;prop=221D;
;propto=221D;prsim=227E;prurel=22B0;pscr=1D4C5;psi=3C8;puncsp=2008;qfr=1D52E;qint=2A0C;qopf=1D562;
;qprime=2057;qscr=1D4C6;quaternions=210D;quatint=2A16;quest=3F;questeq=225F;quot=22;rAarr=21DB;
;rArr=21D2;rAtail=291C;rBarr=290F;rHar=2964;race=223D,331;racute=155;radic=221A;raemptyv=29B3;
;rang=27E9;rangd=2992;range=29A5;rangle=27E9;raquo=BB;rarr=2192;rarrap=2975;rarrb=21E5;rarrbfs=2920;
;rarrc=2933;rarrfs=291E;rarrhk=21AA;rarrlp=21AC;rarrpl=2945;rarrsim=2974;rarrtl=21A3;rarrw=219D;
;ratail=291A;ratio=2236;rationals=211A;rbarr=290D;rbbrk=2773;rbrace=7D;rbrack=5D;rbrke=298C;
;rbrksld=298E;rbrkslu=2990;rcaron=159;rcedil=157;rceil=2309;rcub=7D;rcy=440;rdca=2937;rdldhar=2969;
;rdquo=201D;rdquor=201D;rdsh=21B3;real=211C;realine=211B;realpart=211C;reals=211D;rect=25AD;reg=AE;
;rfisht=297D;rfloor=230B;rfr=1D52F;rhard=21C1;rharu=21C0;rharul=296C;rho=3C1;rhov=3F1;
;rightarrow=2192;rightarrowtail=21A3;rightharpoondown=21C1;rightharpoonup=21C0;rightleftarrows=21C4;
;rightleftharpoons=21CC;rightrightarrows=21C9;rightsquigarrow=219D;rightthreetimes=22CC;ring=2DA;
;risingdotseq=2253;rlarr=21C4;rlhar=21CC;rlm=200F;rmoust=23B1;rmoustache=23B1;rnmid=2AEE;roang=27ED;
;roarr=21FE;robrk=27E7;ropar=2986;ropf=1D563;roplus=2A2E;rotimes=2A35;rpar=29;rpargt=2994;
;rppolint=2A12;rrarr=21C9;rsaquo=203A;rscr=1D4C7;rsh=21B1;rsqb=5D;rsquo=2019;rsquor=2019;
;rthree=22CC;rtimes=22CA;rtri=25B9;rtrie=22B5;rtrif=25B8;rtriltri=29CE;ruluhar=2968;rx=211E;
;sacute=15B;sbquo=201A;sc=227B;scE=2AB4;scap=2AB8;scaron=161;sccue=227D;sce=2AB0;scedil=15F;
;scirc=15D;scnE=2AB6;scnap=2ABA;scnsim=22E9;scpolint=2A13;scsim=227F;scy=441;sdot=22C5;sdotb=22A1;
;sdote=2A66;seArr=21D8;searhk=2925;searr=2198;searrow=2198;sect=A7;semi=3B;seswar=2929;
;setminus=2216;setmn=2216;sext=2736;sfr=1D530;sfrown=2322;sharp=266F;shchcy=449;shcy=448;
;shortmid=2223;shortparallel=2225;shy=AD;sigma=3C3;sigmaf=3C2;sigmav=3C2;sim=223C;simdot=2A6A;
;sime=2243;simeq=2243;simg=2A9E;simgE=2AA0;siml=2A9D;simlE=2A9F;simne=2246;simplus=2A24;
;simrarr=2972;slarr=2190;smallsetminus=2216;smashp=2A33;smeparsl=29E4;smid=2223;smile=2323;smt=2AAA;
;smte=2AAC;smtes=2AAC,FE00;softcy=44C;sol=2F;solb=29C4;solbar=233F;sopf=1D564;spades=2660;
;spadesuit=2660;spar=2225;sqcap=2293;sqcaps=2293,FE00;sqcup=2294;sqcups=2294,FE00;sqsub=228F;
;sqsube=2291;sqsubset=228F;sqsubseteq=2291;sqsup=2290;sqsupe=2292;sqsupset=2290;sqsupseteq=2292;
;squ=25A1;square=25A1;squarf=25AA;squf=25AA;srarr=2192;sscr=1D4C8;ssetmn=2216;ssmile=2323;
;sstarf=22C6;star=2606;starf=2605;straightepsilon=3F5;straightphi=3D5;strns=AF;sub=2282;subE=2AC5;
;subdot=2ABD;sube=2286;subedot=2AC3;submult=2AC1;subnE=2ACB;subne=228A;subplus=2ABF;subrarr=2979;
;subset=2282;subseteq=2286;subseteqq=2AC5;subsetneq=228A;subsetneqq=2ACB;subsim=2AC7;subsub=2AD5;
;subsup=2AD3;succ=227B;succapprox=2AB8;succcurlyeq=227D;succeq=2AB0;succnapprox=2ABA;succneqq=2AB6;
;succnsim=22E9;succsim=227F;sum=2211;sung=266A;sup=2283;sup1=B9;sup2=B2;sup3=B3;supE=2AC6;
;supdot=2ABE;supdsub=2AD8;supe=2287;supedot=2AC4;suphsol=27C9;suphsub=2AD7;suplarr=297B;
;supmult=2AC2;supnE=2ACC;supne=228B;supplus=2AC0;supset=2283;supseteq=2287;supseteqq=2AC6;
;supsetneq=228B;supsetneqq=2ACC;supsim=2AC8;supsub=2AD4;supsup=2AD6;swArr=21D9;swarhk=2926;
;swarr=2199;swarrow=2199;swnwar=292A;szlig=DF;target=2316;tau=3C4;tbrk=23B4;tcaron=165;tcedil=163;
;tcy=442;tdot=20DB;telrec=2315;tfr=1D531;there4=2234;therefore=2234;theta=3B8;thetasym=3D1;
;thetav=3D1;thickapprox=2248;thicksim=223C;thinsp=2009;thkap=2248;thksim=223C;thorn=FE;tilde=2DC;
;times=D7;timesb=22A0;timesbar=2A31;timesd=2A30;tint=222D;toea=2928;top=22A4;topbot=2336;
;topcir=2AF1;topf=1D565;topfork=2ADA;tosa=2929;tprime=2034;trade=2122;triangle=25B5;
;triangledown=25BF;triangleleft=25C3;trianglelefteq=22B4;triangleq=225C;triangleright=25B9;
;trianglerighteq=22B5;tridot=25EC;trie=225C;triminus=2A3A;triplus=2A39;trisb=29CD;tritime=2A3B;
;trpezium=23E2;tscr=1D4C9;tscy=446;tshcy=45B;tstrok=167;twixt=226C;twoheadleftarrow=219E;
;twoheadrightarrow=21A0;uArr=21D1;uHar=2963;uacute=FA;uarr=2191;ubrcy=45E;ubreve=16D;ucirc=FB;
;ucy=443;udarr=21C5;udblac=171;udhar=296E;ufisht=297E;ufr=1D532;ugrave=F9;uharl=21BF;uharr=21BE;
;uhblk=2580;ulcorn=231C;ulcorner=231C;ulcrop=230F;ultri=25F8;umacr=16B;uml=A8;uogon=173;uopf=1D566;
;uparrow=2191;updownarrow=2195;upharpoonleft=21BF;upharpoonright=21BE;uplus=228E;upsi=3C5;upsih=3D2;
;upsilon=3C5;upuparrows=21C8;urcorn=231D;urcorner=231D;urcrop=230E;uring=16F;urtri=25F9;uscr=1D4CA;
;utdot=22F0;utilde=169;utri=25B5;utrif=25B4;uuarr=21C8;uuml=FC;uwangle=29A7;vArr=21D5;vBar=2AE8;
;vBarv=2AE9;vDash=22A8;vangrt=299C;varepsilon=3F5;varkappa=3F0;varnothing=2205;varphi=3D5;varpi=3D6;
;varpropto=221D;varr=2195;varrho=3F1;varsigma=3C2;varsubsetneq=228A,FE00;varsubsetneqq=2ACB,FE00;
;varsupsetneq=228B,FE00;varsupsetneqq=2ACC,FE00;vartheta=3D1;vartriangleleft=22B2;
;vartriangleright=22B3;vcy=432;vdash=22A2;vee=2228;veebar=22BB;veeeq=225A;vellip=22EE;verbar=7C;
;vert=7C;vfr=1D533;vltri=22B2;vnsub=2282,20D2;vnsup=2283,20D2;vopf=1D567;vprop=221D;vrtri=22B3;
;vscr=1D4CB;vsubnE=2ACB,FE00;vsubne=228A,FE00;vsupnE=2ACC,FE00;vsupne=228B,FE00;vzigzag=299A;
;wcirc=175;wedbar=2A5F;wedge=2227;wedgeq=2259;weierp=2118;wfr=1D534;wopf=1D568;wp=2118;wr=2240;
;wreath=2240;wscr=1D4CC;xcap=22C2;xcirc=25EF;xcup=22C3;xdtri=25BD;xfr=1D535;xhArr=27FA;xharr=27F7;
;xi=3BE;xlArr=27F8;xlarr=27F5;xmap=27FC;xnis=22FB;xodot=2A00;xopf=1D569;xoplus=2A01;xotime=2A02;
;xrArr=27F9;xrarr=27F6;xscr=1D4CD;xsqcup=2A06;xuplus=2A04;xutri=25B3;xvee=22C1;xwedge=22C0;
;yacute=FD;yacy=44F;ycirc=177;ycy=44B;yen=A5;yfr=1D536;yicy=457;yopf=1D56A;yscr=1D4CE;yucy=44E;
;yuml=FF;zacute=17A;zcaron=17E;zcy=437;zdot=17C;zeetrf=2128;zeta=3B6;zfr=1D537;zhcy=436;
;zigrarr=21DD;zopf=1D56B;zscr=1D4CF;zwj=200D;zwnj=200C;
"""

## The document in `source`.
export pure parse(source: Str) -> Tree {
  finish(build(new_tree(source, "")), 0)
}

## The nodes that `source` gives inside an element named `context`, as the children of the document.
## Write a context outside HTML as `svg NAME` or `math NAME`.
export pure fragment(source: Str, context: Str = "body") -> Tree {
  var s = append_node(new_tree(source, context), 0, .Element, "html", [], "")
  s.open = [1]
  s.templates = [.InTemplate] when context == "template"
  s = reset_mode(s)
  if context == "plaintext" or context == "textarea" or context == "title" or context in RAW_TEXT {
    let content = clean(s.source)
    s = add_text(s, if context == "textarea" or context == "title" { decode(content) } else { content })
    s.at = s.source.byte_len()
  }
  finish(build(s), 1)
}

## The text inside a node, without comments.
export pure text(tree: Tree, node: Int = 0) -> Str {
  let nodes = tree.nodes
  return nodes[node].text if nodes[node].kind == .Text
  [item.text for item in nodes[node..nodes[node].end] if item.kind == .Text].join("")
}

## The value of an attribute, or null when the node does not have it.
export pure attribute(node: Node, name: Str) -> Str? {
  for item in node.attributes {
    return item.value if item.name == name
  }

  null
}

## The HTML elements below `node` that have one of these names, in document order.
export pure elements(tree: Tree, names: List[Str], node: Int = 0) -> List[Int] {
  let nodes = tree.nodes
  [i for i in range(node + 1, nodes[node].end) if nodes[i].kind == .Element and nodes[i].namespace == .Html and nodes[i].name in names]
}

## Whether an element satisfies any of these selectors.
export pure matches(node: Node, selectors: List[Selector]) -> Bool {
  node.kind == .Element and (selectors |> any selector_matches(node, .))
}

## The matching elements below `node`, in document order.
export pure select(tree: Tree, selectors: List[Selector], node = 0) -> List[Int] {
  let nodes = tree.nodes
  [i for i in range(node + 1, nodes[node].end) if matches(nodes[i], selectors)]
}

## The nearest matching element at or above `node`.
export pure closest(tree: Tree, node: Int, selectors: List[Selector]) -> Int? {
  let item = tree.nodes[node]
  return node when matches(item, selectors)
  return null when item.parent < 0
  closest(tree, item.parent, selectors)
}

pure selector_matches(node: Node, selector: Selector) -> Bool {
  return false when node.kind != .Element
  if selector.tag != null {
    return false when node.name.lower() != selector.tag.lower()
  }
  if selector.id != null {
    return false when attribute_value(node, "id") != selector.id
  }
  let classes = ascii_words(attribute_value(node, "class") ?? "")
  for name in selector.classes {
    return false unless name in classes
  }
  for predicate in selector.attributes {
    return false unless attribute_matches(node, predicate)
  }
  true
}

pure attribute_matches(node: Node, predicate: SelectorAttribute) -> Bool {
  let actual = attribute_value(node, predicate.name)
  return actual != null when predicate.operator == .Presence
  guard let value = actual else { return false }
  let expected = predicate.value
  let left = if predicate.case_insensitive { value.lower() } else { value }
  let right = if predicate.case_insensitive { expected.lower() } else { expected }
  match predicate.operator {
    Presence => true
    Equal => left == right
    Contains => right in left
    Prefix => left.starts_with(right)
    Word => right in ascii_words(left)
  }
}

pure attribute_value(node: Node, name: Str) -> Str? {
  for item in node.attributes {
    return item.value when item.name.lower() == name.lower()
  }
  null
}

pure ascii_words(value: Str) -> List[Str] {
  var word = ""
  collect {
    for character in value {
      if character == " " or character == "\t" or character == "\n" or character == "\r" or character == "\u{c}" {
        yield word unless word == ""
        word = ""
      } else {
        word += character
      }
    }
    yield word unless word == ""
  }
}

## The markup of a node and everything in it. For the document this is the markup of its children.
export pure serialize(tree: Tree, node: Int = 0) -> Str {
  let nodes = tree.nodes
  var pieces: List[Str] = []
  var closing: List[Int] = []
  for i in range(node, nodes[node].end) {
    while !closing.is_empty() and nodes[closing[-1]].end <= i {
      pieces += [f"</{nodes[closing[-1]].name}>"]
      closing = closing[..-1]
    }
    let item = nodes[i]
    match item.kind {
      Document => ()
      Doctype => { pieces += [f"<!DOCTYPE {item.name}>"] }
      Comment => { pieces += [f"<!--{item.text}-->"] }
      Instruction => { pieces += [f"<?{item.name} {item.text}?>"] }
      Text => {
        let raw = item.parent >= 0 and nodes[item.parent].namespace == .Html and (nodes[item.parent].name in RAW_TEXT or nodes[item.parent].name == "plaintext")
        pieces += [if raw { item.text } else { escape_text(item.text) }]
      }
      Element => {
        pieces += ["<" + item.name]
        for each in item.attributes {
          pieces += [f" {each.name}=\"{escape(each.value).replace("\u{a0}", with: "&nbsp;")}\""]
        }
        pieces += [">"]
        closing += [i] when item.namespace != .Html or item.name not in VOID
      }
    }
  }
  while !closing.is_empty() {
    pieces += [f"</{nodes[closing[-1]].name}>"]
    closing = closing[..-1]
  }
  pieces.join("")
}

## The text with `&`, `<`, `>` and `"` replaced, for use in an element or in an attribute value within
## double quotes.
export pure escape(value: Str) -> Str {
  value.replace("&", with: "&amp;").replace("<", with: "&lt;").replace(">", with: "&gt;").replace("\"", with: "&quot;")
}

## The text with each character reference, such as `&amp;` or `&#39;`, replaced by what it stands for.
export pure decode(value: Str) -> Str {
  decode_references(value, false)
}

pure escape_text(value: Str) -> Str {
  value.replace("&", with: "&amp;").replace("\u{a0}", with: "&nbsp;").replace("<", with: "&lt;").replace(">", with: "&gt;")
}

# Characters

pure is_space(byte: Int?) -> Bool {
  byte == SPACE or byte == LF or byte == TAB or byte == FF or byte == CR
}

pure is_letter(byte: Int?) -> Bool {
  guard let b = byte else { return false }
  (b >= 97 and b <= 122) or (b >= 65 and b <= 90)
}

pure is_digit(byte: Int?) -> Bool {
  guard let b = byte else { return false }
  b >= 48 and b <= 57
}

pure lower(value: Str) -> Str {
  let lowered = value.lower()
  return lowered if value.byte_len() == value.count_chars()
  var ascii = value
  for letter in "ABCDEFGHIJKLMNOPQRSTUVWXYZ".split("") {
    ascii = ascii.replace(letter, with: letter.lower())
  }
  ascii
}

pure clean(value: Str) -> Str {
  value.replace("\u{0}", with: "\u{fffd}")
}

pure cut(value: Str, start: Int, end: Int) -> Str {
  value.byte_slice(start, end - start)
}

pure after_spaces(value: Str, start: Int) -> Int {
  var at = start
  while is_space(value.byte_at(at)) {
    at += 1
  }
  at
}

# Whether the ASCII text `word`, in lower case, is at `start` in any case.
pure has_word(value: Str, start: Int, word: Str) -> Bool {
  for i in range(word.byte_len()) {
    let byte = value.byte_at(start + i) ?? 0
    let lowered = if byte >= 65 and byte <= 90 { byte + 32 } else { byte }
    return false if lowered != word.byte_at(i)
  }

  true
}

# Character references

pure scalar(code: Int) -> Str {
  var point = code
  point = REPLACEMENT when code == 0 or code > LAST_SCALAR or (code >= 55296 and code <= 57343)
  point = WINDOWS_1252[code - 128] when code >= 128 and code < 160
  let encoded = if point < 128 {
    [point]
  } else if point < 2048 {
    [192 + point / 64, 128 + point % 64]
  } else if point < 65536 {
    [224 + point / 4096, 128 + point / 64 % 64, 128 + point % 64]
  } else {
    [240 + point / 262144, 128 + point / 4096 % 64, 128 + point / 64 % 64, 128 + point % 64]
  }
  bytes.from_ints(encoded).utf8()?
}

# The number at `start` and where it ends. It stops growing above the last code point.
pure read_number(value: Str, start: Int, base: Int) -> Number {
  var number = 0
  var at = start
  while true {
    let byte = value.byte_at(at) ?? 0
    let digit = if is_digit(byte) { byte - 48 } else if base == 16 and byte >= 97 and byte <= 102 { byte - 87 } else if base == 16 and byte >= 65 and byte <= 70 { byte - 55 } else { -1 }
    break when digit < 0
    number = number * base + digit when number <= LAST_SCALAR
    at += 1
  }
  Number(value: number, end: at)
}

pure named(name: Str) -> Str? {
  guard let at = ENTITIES.find(f";{name}=") else { return null }
  var start = at + name.byte_len() + 2
  var value = ""
  while true {
    let read = read_number(ENTITIES, start, 16)
    value += scalar(read.value)
    return value if ENTITIES.byte_at(read.end) != 44
    start = read.end + 1
  }
  value
}

pure read_reference(value: Str, start: Int, in_attribute: Bool) -> Reference? {
  if value.byte_at(start + 1) == HASH {
    let mark = value.byte_at(start + 2)
    let hexadecimal = mark == 120 or mark == 88
    let from = if hexadecimal { start + 3 } else { start + 2 }
    let read = read_number(value, from, if hexadecimal { 16 } else { 10 })
    return null if read.end == from
    let end = if value.byte_at(read.end) == SEMICOLON { read.end + 1 } else { read.end }
    return Reference(value: scalar(read.value), end: end)
  }
  let from = start + 1
  var end = from
  while end - from < ENTITY_LENGTH and (is_letter(value.byte_at(end)) or is_digit(value.byte_at(end))) {
    end += 1
  }
  if end > from and value.byte_at(end) == SEMICOLON {
    let found = named(cut(value, from, end))
    return Reference(value: found, end: end + 1) if found != null
  }
  end = from + BARE_LENGTH when end - from > BARE_LENGTH
  while end - from >= 2 {
    let name = cut(value, from, end)
    if f";{name};" in BARE_ENTITIES {
      let next = value.byte_at(end)
      return null if in_attribute and (next == EQUALS or is_letter(next) or is_digit(next))
      return Reference(value: named(name) ?? "", end: end)
    }
    end -= 1
  }
  null
}

pure decode_references(value: Str, in_attribute: Bool) -> Str {
  var pieces: List[Str] = []
  var from = 0
  var at = 0
  while true {
    guard let start = value.find("&", at) else { break }
    if let found = read_reference(value, start, in_attribute) {
      pieces += [cut(value, from, start), found.value]
      from = found.end
      at = found.end
    } else {
      at = start + 1
    }
  }
  return value if from == 0
  pieces.join("") + cut(value, from, value.byte_len())
}

# Tokens

pure token(kind: TokenKind, end: Int, name: Str = "", text: Str = "", attributes: List[Attribute] = [], flag: Bool = false) -> Token {
  Token(kind: kind, name: name, text: text, attributes: attributes, flag: flag, end: end)
}

pure starts_markup(source: Str, at: Int) -> Bool {
  let next = source.byte_at(at + 1)
  is_letter(next) or next == BANG or next == QUESTION or (next == SLASH and source.byte_at(at + 2) != null)
}

# The token at `start`. A text goes on to the next markup.
pure read_token(source: Str, start: Int, cdata: Bool) -> Token {
  let size = source.byte_len()
  return token(.Eof, size) if start >= size
  if source.byte_at(start) == LESS and starts_markup(source, start) {
    let next = source.byte_at(start + 1)
    return read_tag(source, start + 1, .StartTag) if is_letter(next)
    if next == SLASH {
      let name = source.byte_at(start + 2)
      return read_tag(source, start + 2, .EndTag) if is_letter(name)
      return token(.Characters, start + 3) if name == GREATER
      return bogus_comment(source, start + 2)
    }
    return read_instruction(source, start + 2) if next == QUESTION
    return read_comment(source, start + 4) if has_word(source, start, "<!--")
    return read_doctype(source, start + 9) if has_word(source, start, "<!doctype")
    if cdata and has_word(source, start, "<![cdata[") and cut(source, start, start + 9) == "<![CDATA[" {
      let end = source.find("]]>", start + 9)
      return token(.Characters, if end == null { size } else { end + 3 }, text: cut(source, start + 9, end ?? size))
    }
    return bogus_comment(source, start + 2)
  }
  var end = start
  while end < size {
    let at = source.find("<", end) ?? size
    end = at
    break when at == size or starts_markup(source, at)
    end = at + 1
  }
  token(.Characters, end, text: decode(cut(source, start, end)))
}

pure bogus_comment(source: Str, start: Int) -> Token {
  let size = source.byte_len()
  let end = source.find(">", start) ?? size
  token(.Remark, end + 1, text: clean(cut(source, start, end)))
}

pure read_comment(source: Str, start: Int) -> Token {
  return token(.Remark, start + 1) if source.byte_at(start) == GREATER
  return token(.Remark, start + 2) if has_word(source, start, "->")
  var from = start
  while true {
    guard let at = source.find("--", from) else { break }
    let next = source.byte_at(at + 2)
    if next == GREATER or (next == BANG and source.byte_at(at + 3) == GREATER) {
      return token(.Remark, if next == BANG { at + 4 } else { at + 3 }, text: clean(cut(source, start, at)))
    }
    from = at + 1
  }
  var rest = cut(source, start, source.byte_len())
  for ending in ["--!", "--", "-"] {
    if rest.ends_with(ending) {
      rest = cut(rest, 0, rest.byte_len() - ending.byte_len())
      break
    }
  }
  token(.Remark, source.byte_len(), text: clean(rest))
}

pure read_instruction(source: Str, start: Int) -> Token {
  let size = source.byte_len()
  let first = source.byte_at(start)
  return token(.Eof, size) if first == null
  return bogus_comment(source, start - 1) if !is_letter(first) and first != 95
  var at = start
  while true {
    let byte = source.byte_at(at)
    break unless is_letter(byte) or is_digit(byte) or byte == HYPHEN or byte == 95
    at += 1
  }
  let next = source.byte_at(at)
  return token(.Eof, size) if next == null
  let name = cut(source, start, at)
  let plain = is_space(next) or next == QUESTION or next == GREATER
  return bogus_comment(source, start - 1) if !plain or lower(name) == "xml" or lower(name) == "xml-stylesheet"
  let from = after_spaces(source, at)
  guard let end = source.find(">", from) else { return token(.Eof, size) }
  let content = cut(source, from, end)
  token(.Directive, end + 1, name: name, text: clean(if content.ends_with("?") { cut(source, from, end - 1) } else { content }))
}

pure read_tag(source: Str, start: Int, kind: TokenKind) -> Token {
  let size = source.byte_len()
  var at = start
  while true {
    let byte = source.byte_at(at)
    return token(.Eof, size) if byte == null
    break when byte == GREATER or byte == SLASH or is_space(byte)
    at += 1
  }
  let name = clean(lower(cut(source, start, at)))
  var attributes: List[Attribute] = []
  var seen: Map[Str, Bool] = {}
  while true {
    let byte = source.byte_at(at)
    return token(.Eof, size) if byte == null
    return token(kind, at + 1, name: name, attributes: attributes) if byte == GREATER
    if byte == SLASH {
      return token(kind, at + 2, name: name, attributes: attributes, flag: true) if source.byte_at(at + 1) == GREATER
      at += 1
      continue
    }
    if is_space(byte) {
      at += 1
      continue
    }
    let from = at
    at += 1
    while true {
      let part = source.byte_at(at)
      return token(.Eof, size) if part == null
      break when part == EQUALS or part == GREATER or part == SLASH or is_space(part)
      at += 1
    }
    let label = clean(lower(cut(source, from, at)))
    var value = ""
    at = after_spaces(source, at)
    if source.byte_at(at) == EQUALS {
      at = after_spaces(source, at + 1)
      let mark = source.byte_at(at)
      if mark == QUOTE or mark == APOSTROPHE {
        guard let end = source.find(if mark == QUOTE { "\"" } else { "'" }, at + 1) else { return token(.Eof, size) }
        value = cut(source, at + 1, end)
        at = end + 1
      } else {
        let value_start = at
        while true {
          let part = source.byte_at(at)
          return token(.Eof, size) if part == null
          break when part == GREATER or is_space(part)
          at += 1
        }
        value = cut(source, value_start, at)
      }
    }
    continue when label in seen
    seen[label] = true
    attributes += [Attribute(name: label, value: decode_references(clean(value), true))]
  }
  token(.Eof, size)
}

# An identifier in quotes at `start`: null when there is none. `end` is -1 when it is not closed.
pure read_identifier(value: Str, start: Int) -> Reference? {
  let mark = value.byte_at(start)
  return null if mark != QUOTE and mark != APOSTROPHE
  let end = value.find(if mark == QUOTE { "\"" } else { "'" }, start + 1)
  Reference(value: cut(value, start + 1, end ?? value.byte_len()), end: if end == null { -1 } else { end + 1 })
}

pure read_doctype(source: Str, start: Int) -> Token {
  let size = source.byte_len()
  let close = source.find(">", start)
  let content = clean(cut(source, start, close ?? size))
  let end = if close == null { size } else { close + 1 }
  let from = after_spaces(content, 0)
  var at = from
  while at < content.byte_len() and !is_space(content.byte_at(at)) {
    at += 1
  }
  let name = lower(cut(content, from, at))
  var quirks = close == null or name == ""
  var ids: List[Attribute] = []
  at = after_spaces(content, at)
  if at < content.byte_len() {
    let public = has_word(content, at, "public")
    if public or has_word(content, at, "system") {
      at = after_spaces(content, at + 6)
      var next: Str? = if public { "public" } else { "system" }
      while next != null {
        let label = next ?? ""
        next = null
        if let id = read_identifier(content, at) {
          ids += [Attribute(name: label, value: id.value)]
          if id.end < 0 {
            quirks = true
          } else {
            at = after_spaces(content, id.end)
            if label == "public" and at < content.byte_len() {
              next = "system"
            }
          }
        } else {
          quirks = true
        }
      }
    } else {
      quirks = true
    }
  }
  token(.Declaration, end, name: name, attributes: ids, flag: quirks)
}

pure ends_name(byte: Int?) -> Bool {
  byte == GREATER or byte == SLASH or is_space(byte)
}

# Where the end tag that closes this raw text begins, or the end of the source.
pure raw_end(source: Str, start: Int, name: Str) -> Int {
  let size = source.byte_len()
  var at = start
  var comment = false
  var nested = false
  while true {
    if name == "script" and comment {
      while at < size and source.byte_at(at) != LESS and source.byte_at(at) != HYPHEN {
        at += 1
      }
      return size if at >= size
      if source.byte_at(at) == HYPHEN {
        if has_word(source, at, "-->") {
          comment = false
          nested = false
        }
        at += 1
        continue
      }
    } else {
      at = source.find("<", at) ?? size
      return size if at >= size
    }
    if name == "script" and !comment and has_word(source, at, "<!--") {
      comment = true
      at += 2
      continue
    }
    if source.byte_at(at + 1) == SLASH and has_word(source, at + 2, name) and ends_name(source.byte_at(at + 2 + name.byte_len())) {
      return at unless nested
      nested = false
    } else if comment and !nested and has_word(source, at, "<script") and ends_name(source.byte_at(at + 7)) {
      nested = true
    }
    at += 1
  }
  size
}

# Nodes

pure new_tree(source: Str, context: Str) -> Builder {
  let text = source.replace("\r\n", with: "\n").replace("\r", with: "\n")
  Builder(
    kinds: [.Document], tags: [""], texts: [""], attributes: [[]],
    parents: [-1], firsts: [-1], lasts: [-1], nexts: [-1], previous: [-1],
    source: text, at: 0, open: [], active: [], mode: .Initial, templates: [], head: -1, form: -1, context: context,
    frameset_ok: true, foster: false, quirks: false, skip_newline: false,
  )
}

# Adds a node that is not in the tree yet. It is the last one.
pure new_node(tree: Builder, kind: Kind, tag: Str, attributes: List[Attribute], text: Str) -> Builder {
  var s = tree
  s.kinds += [kind]
  s.tags += [tag]
  s.attributes += [attributes]
  s.texts += [text]
  s.parents += [-1]
  s.firsts += [-1]
  s.lasts += [-1]
  s.nexts += [-1]
  s.previous += [-1]
  s
}

pure link(tree: Builder, node: Int, parent: Int, before: Int) -> Builder {
  var s = tree
  let earlier = if before < 0 { s.lasts[parent] } else { s.previous[before] }
  s.parents[node] = parent
  s.previous[node] = earlier
  s.nexts[node] = before
  if earlier < 0 {
    s.firsts[parent] = node
  } else {
    s.nexts[earlier] = node
  }
  if before < 0 {
    s.lasts[parent] = node
  } else {
    s.previous[before] = node
  }
  s
}

pure unlink(tree: Builder, node: Int) -> Builder {
  var s = tree
  let parent = s.parents[node]
  return s if parent < 0
  let earlier = s.previous[node]
  let later = s.nexts[node]
  if earlier < 0 {
    s.firsts[parent] = later
  } else {
    s.nexts[earlier] = later
  }
  if later < 0 {
    s.lasts[parent] = earlier
  } else {
    s.previous[later] = earlier
  }
  s.parents[node] = -1
  s.previous[node] = -1
  s.nexts[node] = -1
  s
}

pure append_node(tree: Builder, parent: Int, kind: Kind, tag: Str, attributes: List[Attribute], text: Str) -> Builder {
  var s = tree
  s = new_node(s, kind, tag, attributes, text)
  let node = s.kinds.len() - 1
  s = link(s, node, parent, -1)
  s
}

pure current(tree: Builder) -> Str {
  tree.tags[tree.open[-1]]
}

# The place for a new node in `target`, which is before the table while foster parenting.
pure place_in(tree: Builder, target: Int) -> Place {
  if tree.foster and tree.tags[target] in TABLE_PARTS {
    let template = last_open(tree, ["template"])
    let table = last_open(tree, ["table"])
    return Place(parent: tree.open[template], before: -1) if template > table
    return Place(parent: tree.open[0], before: -1) if table < 0
    let node = tree.open[table]
    return Place(parent: tree.parents[node], before: node) if tree.parents[node] >= 0
    return Place(parent: tree.open[table - 1], before: -1)
  }
  Place(parent: target, before: -1)
}

pure add_text(tree: Builder, text: Str) -> Builder {
  var s = tree
  return s if text == ""
  let place = place_in(s, s.open[-1])
  let earlier = if place.before < 0 { s.lasts[place.parent] } else { s.previous[place.before] }
  if earlier >= 0 and s.kinds[earlier] == .Text {
    s.texts[earlier] = s.texts[earlier] + text
    return s
  }
  s = new_node(s, .Text, "", [], text)
  let node = s.kinds.len() - 1
  s = link(s, node, place.parent, place.before)
  s
}

# Adds a comment or an instruction.
pure add_note(tree: Builder, t: Token, parent: Int? = null) -> Builder {
  var s = tree
  let place = if parent == null { place_in(s, s.open[-1]) } else { Place(parent: parent, before: -1) }
  s = new_node(s, if t.kind == .Remark { .Comment } else { .Instruction }, t.name, [], t.text)
  let node = s.kinds.len() - 1
  s = link(s, node, place.parent, place.before)
  s
}

pure add_element(tree: Builder, tag: Str, attributes: List[Attribute] = []) -> Builder {
  var s = tree
  s = pop(s) when s.open.len() >= DEPTH
  let place = place_in(s, s.open[-1])
  s = new_node(s, .Element, tag, attributes, "")
  let node = s.kinds.len() - 1
  s = link(s, node, place.parent, place.before)
  s.open += [node]
  s
}

pure add_void(tree: Builder, t: Token) -> Builder {
  var s = tree
  s = pop(add_element(s, t.name, t.attributes))
  s
}

# Adds an element that holds only text, and reads that text and the end tag.
pure add_raw(tree: Builder, t: Token) -> Builder {
  var s = tree
  s = add_element(s, t.name, t.attributes)
  let end = raw_end(s.source, s.at, t.name)
  var content = clean(cut(s.source, s.at, end))
  if t.name == "textarea" or t.name == "title" {
    content = decode(content)
    content = cut(content, 1, content.byte_len()) when t.name == "textarea" and content.starts_with("\n")
  }
  if content != "" {
    let parent = s.open[-1]
    s = append_node(s, parent, .Text, "", [], content)
  }
  s.at = read_token(s.source, end, false).end
  s = pop(s)
  s
}

# The stack of open elements

pure pop(tree: Builder) -> Builder {
  var s = tree
  s.open = s.open[..-1]
  s
}

pure last_open(tree: Builder, tags: List[Str]) -> Int {
  var i = tree.open.len() - 1
  while i >= 0 {
    return i if tree.tags[tree.open[i]] in tags
    i -= 1
  }
  -1
}

pure in_template_content(tree: Builder) -> Bool {
  tree.context == "template" or last_open(tree, ["template"]) >= 0
}

pure position(values: List[Int], value: Int) -> Int {
  var i = values.len() - 1
  while i >= 0 {
    return i if values[i] == value
    i -= 1
  }
  -1
}

pure without(values: List[Int], value: Int) -> List[Int] {
  [item for item in values if item != value]
}

pure pop_to(tree: Builder, tags: List[Str]) -> Builder {
  var s = tree
  let at = last_open(s, tags)
  s.open = s.open[..at] when at >= 0
  s
}

pure in_scope(tree: Builder, tags: List[Str], also: List[Str] = [], scope: List[Str] = SCOPE) -> Bool {
  var i = tree.open.len() - 1
  while i >= 0 {
    let tag = tree.tags[tree.open[i]]
    return true if tag in tags
    return false if tag in scope or tag in also
    i -= 1
  }
  false
}

pure in_table(tree: Builder, tags: List[Str]) -> Bool {
  in_scope(tree, tags, scope: TABLE_SCOPE)
}

pure node_in_scope(tree: Builder, node: Int) -> Bool {
  var i = tree.open.len() - 1
  while i >= 0 {
    return true if tree.open[i] == node
    return false if tree.tags[tree.open[i]] in SCOPE
    i -= 1
  }
  false
}

pure pop_implied(tree: Builder, except: Str = "", tags: List[Str] = IMPLIED) -> Builder {
  var s = tree
  while current(s) in tags and current(s) != except {
    s = pop(s)
  }
  s
}

pure close_p(tree: Builder) -> Builder {
  var s = tree
  return s unless in_scope(s, ["p"], also: ["button"])
  s = pop_to(pop_implied(s, except: "p"), ["p"])
  s
}

pure pop_until_current(tree: Builder, tags: List[Str]) -> Builder {
  var s = tree
  while current(s) not in tags {
    s = pop(s)
  }
  s
}

pure reset_mode(tree: Builder) -> Builder {
  var s = tree
  s.mode = mode_for(s)
  s
}

pure mode_for(tree: Builder) -> Mode {
  var i = tree.open.len() - 1
  while i >= 0 {
    let bottom = i == 0
    let tag = if bottom and tree.context != "" { tree.context } else { tree.tags[tree.open[i]] }
    match tag {
      "td" | "th" => { return .InCell unless bottom }
      "tr" => { return .InRow }
      "tbody" | "tfoot" | "thead" => { return .InTableBody }
      "caption" => { return .InCaption }
      "colgroup" => { return .InColumns }
      "table" => { return .InTable }
      "template" => { return tree.templates[-1] }
      "head" => { return .InHead unless bottom }
      "body" => { return .InBody }
      "frameset" => { return .InFrameset }
      "html" => { return if tree.head < 0 { .BeforeHead } else { .AfterHead } }
      else => ()
    }
    i -= 1
  }
  .InBody
}

# Active formatting elements

pure activate(tree: Builder) -> Builder {
  var s = tree
  let node = s.open[-1]
  var same: List[Int] = []
  var i = s.active.len() - 1
  while i >= 0 and s.active[i] != MARKER {
    let other = s.active[i]
    same += [other] when s.tags[other] == s.tags[node] and same_attributes(s.attributes[other], s.attributes[node])
    i -= 1
  }
  s.active = without(s.active, same[-1]) when same.len() >= 3
  s.active += [node]
  s.active = s.active[1..] when s.active.len() > DEPTH
  s
}

pure same_attributes(a: List[Attribute], b: List[Attribute]) -> Bool {
  return false if a.len() != b.len()
  for item in a {
    return false unless b |> any { .name == item.name and .value == item.value }
  }

  true
}

pure mark(tree: Builder) -> Builder {
  var s = tree
  s.active += [MARKER]
  s
}

pure clear_to_marker(tree: Builder) -> Builder {
  var s = tree
  let at = position(s.active, MARKER)
  s.active = if at < 0 { [] } else { s.active[..at] }
  s
}

pure reconstruct(tree: Builder) -> Builder {
  var s = tree
  var i = s.active.len()
  while i > 0 and s.active[i - 1] != MARKER and position(s.open, s.active[i - 1]) < 0 {
    i -= 1
  }
  return s if i == s.active.len()
  while i < s.active.len() and s.open.len() < DEPTH {
    let node = s.active[i]
    let tag = s.tags[node]
    let attributes = s.attributes[node]
    s = add_element(s, tag, attributes)
    s.active[i] = s.open[-1]
    i += 1
  }
  s
}

# The adoption agency algorithm, which handles the end tag of a formatting element.
pure adopt(tree: Builder, t: Token) -> Builder {
  var s = tree
  if current(s) == t.name and position(s.active, s.open[-1]) < 0 {
    s = pop(s)
    return s
  }
  for _ in range(8) {
    var i = s.active.len() - 1
    while i >= 0 and s.active[i] != MARKER and s.tags[s.active[i]] != t.name {
      i -= 1
    }
    if i < 0 or s.active[i] == MARKER {
      s = end_other(s, t)
      return s
    }
    let formatting = s.active[i]
    let formatting_at = position(s.open, formatting)
    if formatting_at < 0 {
      s.active = without(s.active, formatting)
      return s
    }
    return s unless node_in_scope(s, formatting)
    var block_at = formatting_at + 1
    while block_at < s.open.len() and s.tags[s.open[block_at]] not in SPECIAL {
      block_at += 1
    }
    if block_at == s.open.len() {
      s.open = s.open[..formatting_at]
      s.active = without(s.active, formatting)
      return s
    }
    let ancestor = s.open[formatting_at - 1]
    let block = s.open[block_at]
    var bookmark = i
    var last = block
    var at = block_at
    var count = 0
    while true {
      count += 1
      at -= 1
      let node = s.open[at]
      break when node == formatting
      var active_at = position(s.active, node)
      if count > 3 and active_at >= 0 {
        s.active = without(s.active, node)
        bookmark -= 1 when active_at < bookmark
        active_at = -1
      }
      if active_at < 0 {
        s.open = without(s.open, node)
        continue
      }
      let tag = s.tags[node]
      let attributes = s.attributes[node]
      s = new_node(s, .Element, tag, attributes, "")
      let copy = s.kinds.len() - 1
      s.active[active_at] = copy
      s.open[at] = copy
      bookmark = active_at + 1 when last == block
      s = link(unlink(s, last), last, copy, -1)
      last = copy
    }
    let place = place_in(s, ancestor)
    s = link(unlink(s, last), last, place.parent, place.before)
    let attributes = s.attributes[formatting]
    s = new_node(s, .Element, t.name, attributes, "")
    let copy = s.kinds.len() - 1
    var child = s.firsts[block]
    while child >= 0 {
      let next = s.nexts[child]
      s = link(unlink(s, child), child, copy, -1)
      child = next
    }
    s = link(s, copy, block, -1)
    let removed_at = position(s.active, formatting)
    bookmark -= 1 when removed_at < bookmark
    let rest = without(s.active, formatting)
    s.active = rest[..bookmark] + [copy] + rest[bookmark..]
    let open = without(s.open, formatting)
    let below = position(open, block) + 1
    s.open = open[..below] + [copy] + open[below..]
  }
  s
}

# Insertion modes

pure build(tree: Builder) -> Builder {
  var s = tree
  while true {
    let foreign = !s.open.is_empty() and " " in adjusted(s)
    var t = read_token(s.source, s.at, foreign)
    s.at = t.end
    if s.skip_newline {
      t.text = cut(t.text, 1, t.text.byte_len()) when t.kind == .Characters and t.text.starts_with("\n")
      s.skip_newline = false
    }
    continue when t.kind == .Characters and t.text == ""
    if in_foreign(s, t) {
      s = foreign_token(s, t)
    } else {
      let mode = s.mode
      s = by_mode(s, t, mode)
    }
    return s if t.kind == .Eof
  }
  s
}

# The current element, or the context of a fragment when only its root is open.
pure adjusted(tree: Builder) -> Str {
  if tree.open.len() == 1 and tree.context != "" { tree.context } else { current(tree) }
}

pure is_html_point(tree: Builder, node: Int) -> Bool {
  let tag = tree.tags[node]
  return true if tag in HTML_POINTS
  return false if tag != "math annotation-xml"
  for item in tree.attributes[node] {
    return lower(item.value) == "text/html" or lower(item.value) == "application/xhtml+xml" if item.name == "encoding"
  }

  false
}

pure in_foreign(tree: Builder, t: Token) -> Bool {
  return false if tree.open.is_empty() or t.kind == .Eof
  let tag = adjusted(tree)
  return false if " " not in tag
  let start = t.kind == .StartTag
  return false if tag in TEXT_POINTS and (t.kind == .Characters or (start and t.name != "mglyph" and t.name != "malignmark"))
  return false if tag == "math annotation-xml" and start and t.name == "svg"
  let html_point = tag in HTML_POINTS or is_html_point(tree, tree.open[-1])
  !(html_point and (start or t.kind == .Characters))
}

pure add_foreign(tree: Builder, t: Token, space: Str) -> Builder {
  var s = tree
  var name = t.name
  if space == "svg" {
    for proper in SVG_NAMES {
      name = proper when proper.lower() == t.name
    }
  }
  let attributes = collect {
    for item in t.attributes {
      var label = item.name
      if space == "svg" {
        for proper in SVG_ATTRIBUTES {
          label = proper when proper.lower() == item.name
        }
      } else if label == "definitionurl" {
        label = "definitionURL"
      }
      yield Attribute(name: label, value: item.value)
    }
  }
  s = add_element(s, f"{space} {name}", attributes)
  s = pop(s) when t.flag
  s
}

pure foreign_token(tree: Builder, t: Token) -> Builder {
  var s = tree
  match t.kind {
    Characters => {
      let text = t.text.replace("\u{0}", with: "")
      s.frameset_ok = false when leading_spaces(text) < text.byte_len()
      s = add_text(s, clean(t.text))
    }
    Remark | Directive => { s = add_note(s, t) }
    StartTag => {
      let sized = t.attributes |> any { .name == "color" or .name == "face" or .name == "size" }
      if t.name in BREAKOUT or (t.name == "font" and sized) {
        s = leave_foreign(s, t)
        return s
      }
      let space = if adjusted(s).starts_with("svg ") { "svg" } else { "math" }
      s = add_foreign(s, t, space)
    }
    EndTag => {
      if t.name == "br" or t.name == "p" {
        s = leave_foreign(s, t)
        return s
      }
      var i = s.open.len() - 1
      while i > 0 {
        let tag = s.tags[s.open[i]]
        if " " not in tag {
          let mode = s.mode
          s = by_mode(s, t, mode)
          return s
        }
        if lower(tag.split(" ", maxsplit: 1)[1]) == t.name {
          s.open = s.open[..i]
          return s
        }
        i -= 1
      }
    }
    else => ()
  }
  s
}

pure leave_foreign(tree: Builder, t: Token) -> Builder {
  var s = tree
  while " " in current(s) and current(s) not in TEXT_POINTS and !is_html_point(s, s.open[-1]) {
    s = pop(s)
  }
  let mode = s.mode
  s = by_mode(s, t, mode)
  s
}

pure leading_spaces(value: Str) -> Int {
  after_spaces(value, 0)
}

pure in_mode(tree: Builder, t: Token, mode: Mode) -> Builder {
  var s = tree
  s.mode = mode
  s = by_mode(s, t, mode)
  s
}

pure by_mode(tree: Builder, t: Token, mode: Mode) -> Builder {
  var s = tree
  match mode {
    InBody => { s = in_body(s, t) }
    InTable => { s = in_table_mode(s, t) }
    InCaption => { s = in_caption(s, t) }
    InTableBody => { s = in_table_body(s, t) }
    InRow => { s = in_row(s, t) }
    InCell => { s = in_cell(s, t) }
    InTemplate => { s = in_template(s, t) }
    InFrameset | AfterFrameset | AfterAfterFrameset => { s = in_frames(s, t, mode) }
    else => {
      if t.kind == .Characters {
        # These modes treat the spaces at the start of a text apart from the rest.
        let split = leading_spaces(t.text)
        if split == t.text.byte_len() {
          s = in_spaces(s, t, mode)
          return s
        }
        if split > 0 {
          s = in_spaces(s, {...t, text: cut(t.text, 0, split)}, mode)
          let next = s.mode
          s = by_mode(s, {...t, text: cut(t.text, split, t.text.byte_len())}, next)
          return s
        }
      }
      match mode {
        Initial => { s = initial(s, t) }
        BeforeHtml => { s = before_html(s, t) }
        BeforeHead => { s = before_head(s, t) }
        InHead => { s = in_head(s, t) }
        InHeadNoscript => { s = in_head_noscript(s, t) }
        AfterHead => { s = after_head(s, t) }
        InColumns => { s = in_columns(s, t) }
        AfterBody => { s = after_body(s, t) }
        else => { s = after_after_body(s, t) }
      }
    }
  }
  s
}

pure in_spaces(tree: Builder, t: Token, mode: Mode) -> Builder {
  var s = tree
  match mode {
    Initial | BeforeHtml | BeforeHead => ()
    AfterBody | AfterAfterBody => { s = in_body(s, t) }
    else => { s = add_text(s, t.text) }
  }
  s
}

pure initial(tree: Builder, t: Token) -> Builder {
  var s = tree
  match t.kind {
    Remark | Directive => { s = add_note(s, t, parent: 0) }
    Declaration => {
      s.quirks = is_quirks(t)
      s.mode = .BeforeHtml
      s = append_node(s, 0, .Doctype, t.name, t.attributes, "")
    }
    else => {
      s.quirks = true
      s = in_mode(s, t, .BeforeHtml)
    }
  }
  s
}

pure is_quirks(t: Token) -> Bool {
  return true if t.flag or t.name != "html"
  var public: Str? = null
  var system: Str? = null
  for item in t.attributes {
    public = lower(item.value) when item.name == "public"
    system = lower(item.value) when item.name == "system"
  }
  return true if system == "http://www.ibm.com/data/dtd/v11/ibmxhtml1-transitional.dtd"
  guard let id = public else { return false }
  return true if id in QUIRKS_IDS or starts_with_any(id, QUIRKS_PREFIXES)
  system == null and starts_with_any(id, FRAME_PREFIXES)
}

pure starts_with_any(value: Str, prefixes: List[Str]) -> Bool {
  prefixes |> any { |prefix| value.starts_with(prefix) }
}

pure before_html(tree: Builder, t: Token) -> Builder {
  var s = tree
  if t.kind == .Remark or t.kind == .Directive {
    s = add_note(s, t, parent: 0)
    return s
  }
  return s if t.kind == .Declaration or (t.kind == .EndTag and t.name not in ["head", "body", "html", "br"])
  let start = t.kind == .StartTag and t.name == "html"
  s = append_node(s, 0, .Element, "html", if start { t.attributes } else { [] }, "")
  s.open = [s.kinds.len() - 1]
  s.mode = .BeforeHead
  s = before_head(s, t) unless start
  s
}

pure before_head(tree: Builder, t: Token) -> Builder {
  var s = tree
  if t.kind == .Remark or t.kind == .Directive {
    s = add_note(s, t)
    return s
  }
  return s if t.kind == .Declaration or (t.kind == .EndTag and t.name not in ["head", "body", "html", "br"])
  if t.kind == .StartTag and t.name == "html" {
    s = in_body(s, t)
    return s
  }
  let start = t.kind == .StartTag and t.name == "head"
  s = add_element(s, "head", if start { t.attributes } else { [] })
  s.head = s.open[-1]
  s.mode = .InHead
  s = in_head(s, t) unless start
  s
}

pure in_head(tree: Builder, t: Token) -> Builder {
  var s = tree
  match t.kind {
    Remark | Directive => {
      s = add_note(s, t)
      return s
    }
    Declaration => { return s }
    StartTag => {
      match t.name {
        "html" => {
          s = in_body(s, t)
          return s
        }
        "base" | "basefont" | "bgsound" | "link" | "meta" => {
          s = add_void(s, t)
          return s
        }
        "title" | "noframes" | "style" | "script" => {
          s = add_raw(s, t)
          return s
        }
        "noscript" => {
          s = add_element(s, t.name, t.attributes)
          s.mode = .InHeadNoscript
          return s
        }
        "template" => {
          s = mark(add_element(s, t.name, t.attributes))
          s.frameset_ok = false
          s.mode = .InTemplate
          s.templates += [.InTemplate]
          return s
        }
        "head" => { return s }
        else => ()
      }
    }
    EndTag => {
      match t.name {
        "head" => {
          s = pop(s)
          s.mode = .AfterHead
          return s
        }
        "template" => {
          s = end_template(s)
          return s
        }
        "body" | "html" | "br" => ()
        else => { return s }
      }
    }
    else => ()
  }
  s = in_mode(pop(s), t, .AfterHead)
  s
}

pure end_template(tree: Builder) -> Builder {
  var s = tree
  return s if last_open(s, ["template"]) < 0
  s = pop_implied(s, tags: IMPLIED_IN_TEMPLATE)
  s = clear_to_marker(pop_to(s, ["template"]))
  s.templates = s.templates[..-1]
  s = reset_mode(s)
  s
}

pure in_head_noscript(tree: Builder, t: Token) -> Builder {
  var s = tree
  match t.kind {
    Remark | Directive => {
      s = add_note(s, t)
      return s
    }
    Declaration => { return s }
    StartTag => {
      match t.name {
        "html" => {
          s = in_body(s, t)
          return s
        }
        "basefont" | "bgsound" | "link" | "meta" | "noframes" | "style" => {
          s = in_head(s, t)
          return s
        }
        "head" | "noscript" => { return s }
        else => ()
      }
    }
    EndTag => {
      if t.name == "noscript" {
        s = pop(s)
        s.mode = .InHead
        return s
      }
      return s if t.name != "br"
    }
    else => ()
  }
  s = in_mode(pop(s), t, .InHead)
  s
}

pure after_head(tree: Builder, t: Token) -> Builder {
  var s = tree
  match t.kind {
    Remark | Directive => {
      s = add_note(s, t)
      return s
    }
    Declaration => { return s }
    StartTag => {
      match t.name {
        "html" => {
          s = in_body(s, t)
          return s
        }
        "body" => {
          s = add_element(s, t.name, t.attributes)
          s.frameset_ok = false
          s.mode = .InBody
          return s
        }
        "frameset" => {
          s = add_element(s, t.name, t.attributes)
          s.mode = .InFrameset
          return s
        }
        "base" | "basefont" | "bgsound" | "link" | "meta" | "noframes" | "script" | "style" | "template" | "title" => {
          let head = s.head
          s.open += [head]
          s = in_head(s, t)
          s.open = without(s.open, head)
          return s
        }
        "head" => { return s }
        else => ()
      }
    }
    EndTag => {
      if t.name == "template" {
        s = end_template(s)
        return s
      }
      return s if t.name not in ["body", "html", "br"]
    }
    else => ()
  }
  s = add_element(s, "body")
  s.frameset_ok = true
  s = in_mode(s, t, .InBody)
  s
}

pure in_body(tree: Builder, t: Token) -> Builder {
  var s = tree
  match t.kind {
    Characters => {
      let text = t.text.replace("\u{0}", with: "")
      return s if text == ""
      s = reconstruct(s)
      s.frameset_ok = false when leading_spaces(text) < text.byte_len()
      s = add_text(s, text)
    }
    Remark | Directive => { s = add_note(s, t) }
    Declaration => ()
    StartTag => { s = start_in_body(s, t) }
    EndTag => { s = end_in_body(s, t) }
    Eof => { s = in_template(s, t) unless s.templates.is_empty() }
  }
  s
}

pure merge_attributes(tree: Builder, node: Int, attributes: List[Attribute]) -> Builder {
  var s = tree
  let present = s.attributes[node]
  s.attributes[node] = present + [item for item in attributes if present |> all { .name != item.name }]
  s
}

pure start_in_body(tree: Builder, t: Token) -> Builder {
  var s = tree
  match t.name {
    "html" => {
      let root = s.open[0]
      s = merge_attributes(s, root, t.attributes) when last_open(s, ["template"]) < 0
    }
    "base" | "basefont" | "bgsound" | "link" | "meta" | "noframes" | "script" | "style" | "template" | "title" => { s = in_head(s, t) }
    "body" => {
      return s if s.open.len() < 2 or s.tags[s.open[1]] != "body" or last_open(s, ["template"]) >= 0
      s.frameset_ok = false
      let body = s.open[1]
      s = merge_attributes(s, body, t.attributes)
    }
    "frameset" => {
      return s if s.open.len() < 2 or s.tags[s.open[1]] != "body" or !s.frameset_ok
      let body = s.open[1]
      s = unlink(s, body)
      s.open = s.open[..1]
      s = add_element(s, t.name, t.attributes)
      s.mode = .InFrameset
    }
    "address" | "article" | "aside" | "blockquote" | "center" | "details" | "dialog" | "dir" | "div" | "dl" | "fieldset" | "figcaption" | "figure" | "footer" | "header" | "hgroup" | "main" | "menu" | "nav" | "ol" | "p" | "search" | "section" | "summary" | "ul" => { s = add_element(close_p(s), t.name, t.attributes) }
    "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => {
      s = close_p(s)
      s = pop(s) when current(s) in HEADINGS
      s = add_element(s, t.name, t.attributes)
    }
    "pre" | "listing" => {
      s = add_element(close_p(s), t.name, t.attributes)
      s.skip_newline = true
      s.frameset_ok = false
    }
    "form" => {
      let templated = in_template_content(s)
      return s if s.form >= 0 and !templated
      s = add_element(close_p(s), t.name, t.attributes)
      s.form = s.open[-1] when !templated
    }
    "li" | "dd" | "dt" => {
      s.frameset_ok = false
      let same = if t.name == "li" { ["li"] } else { ["dd", "dt"] }
      var i = s.open.len() - 1
      while i >= 0 {
        let tag = s.tags[s.open[i]]
        if tag in same {
          s = pop_to(pop_implied(s, except: tag), [tag])
          break
        }
        break when tag in SPECIAL and tag not in ["address", "div", "p"]
        i -= 1
      }
      s = add_element(close_p(s), t.name, t.attributes)
    }
    "plaintext" => {
      s = add_element(close_p(s), t.name, t.attributes)
      let rest = clean(cut(s.source, s.at, s.source.byte_len()))
      s.at = s.source.byte_len()
      s = add_text(reconstruct(s), rest) unless rest == ""
    }
    "button" => {
      s = pop_to(pop_implied(s), ["button"]) when in_scope(s, ["button"])
      s = add_element(reconstruct(s), t.name, t.attributes)
      s.frameset_ok = false
    }
    "a" => {
      var i = s.active.len() - 1
      while i >= 0 and s.active[i] != MARKER {
        let node = s.active[i]
        if s.tags[node] == "a" {
          s = adopt(s, t)
          s.active = without(s.active, node)
          s.open = without(s.open, node)
          break
        }
        i -= 1
      }
      s = activate(add_element(reconstruct(s), t.name, t.attributes))
    }
    "b" | "big" | "code" | "em" | "font" | "i" | "s" | "small" | "strike" | "strong" | "tt" | "u" => { s = activate(add_element(reconstruct(s), t.name, t.attributes)) }
    "nobr" => {
      s = reconstruct(s)
      s = reconstruct(adopt(s, t)) when in_scope(s, ["nobr"])
      s = activate(add_element(s, t.name, t.attributes))
    }
    "applet" | "marquee" | "object" => {
      s = mark(add_element(reconstruct(s), t.name, t.attributes))
      s.frameset_ok = false
    }
    "table" => {
      s = close_p(s) when !s.quirks
      s = add_element(s, t.name, t.attributes)
      s.frameset_ok = false
      s.mode = .InTable
    }
    "area" | "br" | "embed" | "img" | "image" | "keygen" | "wbr" => {
      let name = if t.name == "image" { "img" } else { t.name }
      s = add_void(reconstruct(s), {...t, name: name})
      s.frameset_ok = false
    }
    "input" => {
      return s if s.context == "select"
      s = pop_to(s, ["select"]) when in_scope(s, ["select"])
      s = add_void(reconstruct(s), t)
      s.frameset_ok = false when !is_hidden(t)
    }
    "param" | "source" | "track" => { s = add_void(s, t) }
    "hr" => {
      s = close_p(s)
      s = pop_implied(s) when in_scope(s, ["select"])
      s = add_void(s, t)
      s.frameset_ok = false
    }
    "textarea" | "iframe" => {
      s.frameset_ok = false
      s = add_raw(s, t)
    }
    "xmp" => {
      s = reconstruct(close_p(s))
      s.frameset_ok = false
      s = add_raw(s, t)
    }
    "noembed" => { s = add_raw(s, t) }
    "select" => {
      return s if s.context == "select"
      if in_scope(s, ["select"]) {
        s = pop_to(s, ["select"])
        return s
      }
      s = add_element(reconstruct(s), t.name, t.attributes)
      s.frameset_ok = false
    }
    "option" | "optgroup" => {
      if in_scope(s, ["select"]) {
        s = pop_implied(s, except: if t.name == "option" { "optgroup" } else { "" })
      } else if current(s) == "option" {
        s = pop(s)
      }
      s = add_element(reconstruct(s), t.name, t.attributes)
    }
    "rb" | "rtc" | "rp" | "rt" => {
      let except = if t.name == "rp" or t.name == "rt" { "rtc" } else { "" }
      s = pop_implied(s, except: except) when in_scope(s, ["ruby"])
      s = add_element(s, t.name, t.attributes)
    }
    "math" | "svg" => { s = add_foreign(reconstruct(s), t, t.name) }
    "caption" | "col" | "colgroup" | "frame" | "head" | "tbody" | "td" | "tfoot" | "th" | "thead" | "tr" => ()
    else => { s = add_element(reconstruct(s), t.name, t.attributes) }
  }
  s
}

pure is_hidden(t: Token) -> Bool {
  t.attributes |> any { .name == "type" and lower(.value) == "hidden" }
}

pure end_in_body(tree: Builder, t: Token) -> Builder {
  var s = tree
  match t.name {
    "template" => { s = end_template(s) }
    "body" | "html" => {
      return s unless in_scope(s, ["body"])
      s.mode = .AfterBody
      s = after_body(s, t) unless t.name == "body"
    }
    "address" | "article" | "aside" | "blockquote" | "button" | "center" | "details" | "dialog" | "dir" | "div" | "dl" | "fieldset" | "figcaption" | "figure" | "footer" | "header" | "hgroup" | "listing" | "main" | "menu" | "nav" | "ol" | "pre" | "search" | "section" | "select" | "summary" | "ul" => { s = pop_to(pop_implied(s), [t.name]) when in_scope(s, [t.name]) }
    "form" => {
      if in_template_content(s) {
        s = pop_to(pop_implied(s), ["form"]) when in_scope(s, ["form"])
        return s
      }
      let form = s.form
      s.form = -1
      return s if form < 0 or !node_in_scope(s, form)
      s = pop_implied(s)
      s.open = without(s.open, form)
    }
    "p" => {
      if !in_scope(s, ["p"], also: ["button"]) {
        s = add_void(s, token(.StartTag, t.end, name: "p"))
        return s
      }
      s = close_p(s)
    }
    "li" => {
      return s unless in_scope(s, ["li"], also: ["ol", "ul"])
      s = pop_to(pop_implied(s, except: "li"), ["li"])
    }
    "dd" | "dt" => {
      return s unless in_scope(s, [t.name])
      s = pop_to(pop_implied(s, except: t.name), [t.name])
    }
    "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => { s = pop_to(pop_implied(s), HEADINGS) when in_scope(s, HEADINGS) }
    "applet" | "marquee" | "object" => { s = clear_to_marker(pop_to(pop_implied(s), [t.name])) when in_scope(s, [t.name]) }
    "br" => { s = start_in_body(s, token(.StartTag, t.end, name: "br")) }
    else => {
      if t.name in FORMATTING {
        s = adopt(s, t)
      } else {
        s = end_other(s, t)
      }
    }
  }
  s
}

pure end_other(tree: Builder, t: Token) -> Builder {
  var s = tree
  var i = s.open.len() - 1
  while i >= 0 {
    let tag = s.tags[s.open[i]]
    if tag == t.name {
      s = pop_implied(s, except: t.name)
      s.open = s.open[..i] when i < s.open.len()
      return s
    }
    return s if tag in SPECIAL
    i -= 1
  }
  s
}

pure in_table_mode(tree: Builder, t: Token) -> Builder {
  var s = tree
  match t.kind {
    Characters => {
      if current(s) in TABLE_PARTS or current(s) == "template" {
        let text = t.text.replace("\u{0}", with: "")
        if leading_spaces(text) == text.byte_len() {
          s = add_text(s, text)
          return s
        }
      }
    }
    Remark | Directive => {
      s = add_note(s, t)
      return s
    }
    Declaration => { return s }
    Eof => {
      s = in_body(s, t)
      return s
    }
    StartTag => {
      match t.name {
        "caption" => {
          s = add_element(mark(pop_until_current(s, TABLE_SCOPE)), t.name, t.attributes)
          s.mode = .InCaption
          return s
        }
        "colgroup" => {
          s = add_element(pop_until_current(s, TABLE_SCOPE), t.name, t.attributes)
          s.mode = .InColumns
          return s
        }
        "col" => {
          s = in_mode(add_element(pop_until_current(s, TABLE_SCOPE), "colgroup"), t, .InColumns)
          return s
        }
        "tbody" | "tfoot" | "thead" => {
          s = add_element(pop_until_current(s, TABLE_SCOPE), t.name, t.attributes)
          s.mode = .InTableBody
          return s
        }
        "td" | "th" | "tr" => {
          s = in_mode(add_element(pop_until_current(s, TABLE_SCOPE), "tbody"), t, .InTableBody)
          return s
        }
        "table" => {
          return s unless in_table(s, ["table"])
          s = reset_mode(pop_to(s, ["table"]))
          let mode = s.mode
          s = by_mode(s, t, mode)
          return s
        }
        "script" | "style" | "template" => {
          s = in_head(s, t)
          return s
        }
        "input" => {
          if is_hidden(t) {
            s = add_void(s, t)
            return s
          }
        }
        "form" => {
          let templated = in_template_content(s)
          return s if s.form >= 0 and !templated
          s = add_element(s, t.name, t.attributes)
          s.form = s.open[-1] when !templated
          s = pop(s)
          return s
        }
        else => ()
      }
    }
    EndTag => {
      match t.name {
        "table" => {
          s = reset_mode(pop_to(s, ["table"])) when in_table(s, ["table"])
          return s
        }
        "body" | "caption" | "col" | "colgroup" | "html" | "tbody" | "td" | "tfoot" | "th" | "thead" | "tr" => { return s }
        "template" => {
          s = end_template(s)
          return s
        }
        else => ()
      }
    }
  }
  s.foster = true
  s = in_body(s, t)
  s.foster = false
  s
}

pure in_caption(tree: Builder, t: Token) -> Builder {
  var s = tree
  let start = t.kind == .StartTag and t.name in ["caption", "col", "colgroup", "tbody", "td", "tfoot", "th", "thead", "tr"]
  let end = t.kind == .EndTag and (t.name == "caption" or t.name == "table")
  if start or end {
    return s unless in_table(s, ["caption"])
    s = clear_to_marker(pop_to(pop_implied(s), ["caption"]))
    s.mode = .InTable
    s = in_table_mode(s, t) unless t.kind == .EndTag and t.name == "caption"
    return s
  }
  return s if t.kind == .EndTag and t.name in ["body", "col", "colgroup", "html", "tbody", "td", "tfoot", "th", "thead", "tr"]
  s = in_body(s, t)
  s
}

pure in_columns(tree: Builder, t: Token) -> Builder {
  var s = tree
  match t.kind {
    Remark | Directive => {
      s = add_note(s, t)
      return s
    }
    Declaration => { return s }
    Eof => {
      s = in_body(s, t)
      return s
    }
    StartTag => {
      if t.name == "html" {
        s = in_body(s, t)
        return s
      }
      if t.name == "col" {
        s = add_void(s, t)
        return s
      }
      if t.name == "template" {
        s = in_head(s, t)
        return s
      }
    }
    EndTag => {
      return s if t.name == "col"
      if t.name == "template" {
        s = end_template(s)
        return s
      }
    }
    else => ()
  }
  return s if current(s) != "colgroup"
  s = pop(s)
  s.mode = .InTable
  s = in_table_mode(s, t) unless t.kind == .EndTag and t.name == "colgroup"
  s
}

pure in_table_body(tree: Builder, t: Token) -> Builder {
  var s = tree
  let context = ["html", "tbody", "template", "tfoot", "thead"]
  let sections = ["tbody", "tfoot", "thead"]
  if t.kind == .StartTag {
    if t.name == "tr" {
      s = add_element(pop_until_current(s, context), t.name, t.attributes)
      s.mode = .InRow
      return s
    }
    if t.name == "td" or t.name == "th" {
      s = in_mode(add_element(pop_until_current(s, context), "tr"), t, .InRow)
      return s
    }
  }
  let section_end = t.kind == .EndTag and t.name in sections
  let leaves = t.kind == .StartTag and t.name in ["caption", "col", "colgroup", "tbody", "tfoot", "thead"]
  if section_end or leaves or (t.kind == .EndTag and t.name == "table") {
    return s unless in_table(s, if section_end { [t.name] } else { sections })
    s = pop(pop_until_current(s, context))
    s.mode = .InTable
    s = in_table_mode(s, t) unless section_end
    return s
  }
  return s if t.kind == .EndTag and t.name in ["body", "caption", "col", "colgroup", "html", "td", "th", "tr"]
  s = in_table_mode(s, t)
  s
}

pure in_row(tree: Builder, t: Token) -> Builder {
  var s = tree
  let context = ["html", "template", "tr"]
  if t.kind == .StartTag and (t.name == "td" or t.name == "th") {
    s = mark(add_element(pop_until_current(s, context), t.name, t.attributes))
    s.mode = .InCell
    return s
  }
  let row_end = t.kind == .EndTag and t.name == "tr"
  let section_end = t.kind == .EndTag and t.name in ["tbody", "tfoot", "thead"]
  let leaves = t.kind == .StartTag and t.name in ["caption", "col", "colgroup", "tbody", "tfoot", "thead", "tr"]
  if row_end or section_end or leaves or (t.kind == .EndTag and t.name == "table") {
    return s if section_end and !in_table(s, [t.name])
    return s unless in_table(s, ["tr"])
    s = pop(pop_until_current(s, context))
    s.mode = .InTableBody
    s = in_table_body(s, t) unless row_end
    return s
  }
  return s if t.kind == .EndTag and t.name in ["body", "caption", "col", "colgroup", "html", "td", "th"]
  s = in_table_mode(s, t)
  s
}

pure in_cell(tree: Builder, t: Token) -> Builder {
  var s = tree
  let cells = ["td", "th"]
  if t.kind == .EndTag and t.name in cells {
    return s unless in_table(s, [t.name])
    s = clear_to_marker(pop_to(pop_implied(s), [t.name]))
    s.mode = .InRow
    return s
  }
  return s if t.kind == .EndTag and t.name in ["body", "caption", "col", "colgroup", "html"]
  let start = t.kind == .StartTag and t.name in ["caption", "col", "colgroup", "tbody", "td", "tfoot", "th", "thead", "tr"]
  let end = t.kind == .EndTag and t.name in TABLE_PARTS
  if start or end {
    return s unless in_table(s, if start { cells } else { [t.name] })
    s = in_mode(clear_to_marker(pop_to(pop_implied(s), cells)), t, .InRow)
    return s
  }
  s = in_body(s, t)
  s
}

pure in_template(tree: Builder, t: Token) -> Builder {
  var s = tree
  match t.kind {
    StartTag => {
      let mode = match t.name {
        "base" | "basefont" | "bgsound" | "link" | "meta" | "noframes" | "script" | "style" | "template" | "title" => {
          s = in_head(s, t)
          return s
        }
        "caption" | "colgroup" | "tbody" | "tfoot" | "thead" => InTable
        "col" => InColumns
        "tr" => InTableBody
        "td" | "th" => InRow
        else => InBody
      }
      s.templates = s.templates[..-1] + [mode]
      s = in_mode(s, t, mode)
    }
    EndTag => { s = end_template(s) when t.name == "template" }
    Eof => {
      return s if last_open(s, ["template"]) < 0
      s = clear_to_marker(pop_to(s, ["template"]))
      s.templates = s.templates[..-1]
      s = reset_mode(s)
      let mode = s.mode
      s = by_mode(s, t, mode)
    }
    else => { s = in_body(s, t) }
  }
  s
}

pure after_body(tree: Builder, t: Token) -> Builder {
  var s = tree
  let root = s.open[0]
  match t.kind {
    Remark | Directive => {
      s = add_note(s, t, parent: root)
      return s
    }
    Declaration | Eof => { return s }
    StartTag => {
      if t.name == "html" {
        s = in_body(s, t)
        return s
      }
    }
    EndTag => {
      if t.name == "html" {
          s.mode = .AfterAfterBody when s.context == ""
        return s
      }
    }
    else => ()
  }
  s = in_mode(s, t, .InBody)
  s
}

pure after_after_body(tree: Builder, t: Token) -> Builder {
  var s = tree
  if t.kind == .Remark or t.kind == .Directive {
    s = add_note(s, t, parent: 0)
    return s
  }
  return s if t.kind == .Eof
  if t.kind == .Declaration or (t.kind == .StartTag and t.name == "html") {
    s = in_body(s, t)
    return s
  }
  s = in_mode(s, t, .InBody)
  s
}

pure in_frames(tree: Builder, t: Token, mode: Mode) -> Builder {
  var s = tree
  match t.kind {
    Characters => {
      s = add_text(s, rx"[^\t\n\f\r ]".replace(t.text, with: ""))
      return s
    }
    Remark | Directive => {
      if mode == .AfterAfterFrameset {
        s = add_note(s, t, parent: 0)
        return s
      }
      s = add_note(s, t)
      return s
    }
    StartTag => {
      if t.name == "html" {
        s = in_body(s, t)
        return s
      }
      if t.name == "noframes" {
        s = in_head(s, t)
        return s
      }
      return s if mode != .InFrameset
      if t.name == "frameset" {
        s = add_element(s, t.name, t.attributes)
        return s
      }
      if t.name == "frame" {
        s = add_void(s, t)
        return s
      }
    }
    EndTag => {
      if t.name == "frameset" and mode == .InFrameset and s.open.len() > 1 {
        s = pop(s)
        s.mode = .AfterFrameset when s.context == "" and current(s) != "frameset"
      } else if t.name == "html" and mode == .AfterFrameset {
        s.mode = .AfterAfterFrameset
      }
    }
    else => ()
  }
  s
}

# Numbers the nodes below `root` in document order.
pure finish(tree: Builder, root: Int) -> Tree {
  var order = [root]
  var parents = [-1]
  var children: List[List[Int]] = [[]]
  var ends = [1]
  var above = [0]
  var node = tree.firsts[root]
  while node >= 0 {
    let id = order.len()
    order += [node]
    parents += [above[-1]]
    children += [[]]
    ends += [id + 1]
    children[above[-1]] += [id]
    if tree.firsts[node] >= 0 {
      above += [id]
      node = tree.firsts[node]
      continue
    }
    while node >= 0 and tree.nexts[node] < 0 {
      node = if above.len() > 1 { order[above[-1]] } else { -1 }
      if node >= 0 {
        ends[above[-1]] = order.len()
        above = above[..-1]
      }
    }
    node = tree.nexts[node] when node >= 0
  }
  ends[0] = order.len()
  let nodes = collect {
    for i, source in order {
      let tag = tree.tags[source]
      let foreign = tree.kinds[source] == .Element and " " in tag and (tag.starts_with("svg ") or tag.starts_with("math "))
      yield Node(
        kind: if i == 0 { .Document } else { tree.kinds[source] },
        namespace: if !foreign { .Html } else if tag.starts_with("svg ") { .Svg } else { .MathMl },
        name: if i == 0 { "" } else if foreign { tag.split(" ", maxsplit: 1)[1] } else { tag },
        text: tree.texts[source],
        attributes: if i == 0 { [] } else { tree.attributes[source] },
        parent: parents[i],
        children: children[i],
        end: ends[i],
      )
    }
  }
  Tree(nodes: nodes, quirks: tree.quirks)
}
