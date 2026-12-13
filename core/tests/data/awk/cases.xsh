##! Cases for the awk differential matrix; see regenerate.xsh.
##!
##! Every case is an argument vector (after the applet name), optional stdin, and optional files created in the
##! working directory. Expected results are not written here: `regenerate.xsh -- generate` records what GNU awk
##! produced. The subscripts of the for-in order cases came from Python's random module and are kept here as data.

## A file created in the working directory before the run.
export type File = {name: Str, text: Str}

## The permission bits given to a file, as a number.
export type Mode = {name: Str, mode: Int}

## A symbolic link created in the working directory.
export type Link = {name: Str, target: Str}

## An environment variable of the run.
export type Variable = {name: Str, value: Str}

## What this implementation prints on `channel` (stdout, stderr or status) instead of what GNU awk printed.
export type Override = {channel: Str, value: Str}

## One case. `xsh` and `loose` record known deviations from the oracle: the output this implementation gives
## instead, and the channels that are not compared. `reason` explains a deviation and is not written to cases.json.
export type Case = {
  name: Str,
  args: List[Str],
  stdin: Bytes,
  files: List[File],
  modes: List[Mode],
  links: List[Link],
  dirs: List[Str],
  env: List[Variable],
  xsh: List[Override],
  loose: List[Str],
  reason: Str,
}

# A known deviation from the oracle; see `Case`.
type Deviation = {name: Str, reason: Str, xsh: List[Override], loose: List[Str]}

const text = "alpha beta gamma\none two three four\n\nlast line here\n"
const nums = "10 20 30\n4 5 6\n7 8 9\n"
const csv_text = "a,b,c\n1,2,3\nx,,z\n"
const file3 = [{name: "f", text: "l1\nl2\nl3\n"}]
const fil = [{name: "f", text: "l1\nl2\n"}]
const rxi = "abc\nABC\na.c\na+c\nac\naac\naaac\nfoo bar\nfoo_bar\n x\n\n[x]\na]b\na-b\na\\b\n^caret\ndollar$\n12 34\ntab\there\n"
const lib_double = "function f(x) { return x * 2 }\n"
const lib_print = "BEGIN { print \"lib\" }\n"

# The first 200 distinct subscripts that random.Random(2024) produced for the Python table.
const words = [
  "ltm0q8p5",
  "07nt8v",
  "en3j8n0dw",
  "3hiuyvw",
  "u10u",
  "0onc",
  "bq6u",
  "hvop3xi",
  "x5jq",
  "vv3kivn",
  "gl",
  "j",
  "pwofmsp3",
  "4710m",
  "tt",
  "i_q7g",
  "nmyl6ouw",
  "8",
  "ehod7in",
  "6l",
  "5kkf",
  "g9b",
  "9l",
  "uahrbldgn",
  "m3l4",
  "r32nz2",
  "inktzml",
  "3ahvao",
  "0cn3959d1",
  "a6v9qk",
  "g1ei",
  "bvt",
  "5kx31",
  "ukchhx1l",
  "gd1brohu8",
  "n_g",
  "gr19koa",
  "hmy8_02_l",
  "9srw",
  "hzzsu67o",
  "wo03",
  "sm38d",
  "ynq07",
  "us8",
  "f6o",
  "rsp7ysl4",
  "byeig1",
  "meqcq7",
  "1km4",
  "e3hgr",
  "ygo",
  "ksiy",
  "iv",
  "vv9pbry",
  "_rk",
  "qn9i18mii",
  "qbh1",
  "0c4jrx3ws",
  "29csly5x",
  "5xke69rml",
  "3uajh1ds",
  "f4",
  "n76ou6t5",
  "dn84p",
  "uqvci",
  "8qwwjdwau",
  "mls37d",
  "g4q",
  "d0miixa",
  "x0phv2ua",
  "02mih605z",
  "2oc27erh",
  "8xeu44",
  "0y6qh",
  "p",
  "1kjmaardg",
  "kop7re",
  "cqw",
  "7x",
  "kgxqa_681",
  "pcjwr8a3",
  "x2dj",
  "veh3",
  "fo",
  "f",
  "3nm",
  "40f0",
  "y7rjpxmj4",
  "i",
  "0p1zk",
  "y2_hr8q",
  "uhx",
  "w5",
  "mi",
  "i3gz3__02",
  "u_u7plo0",
  "6",
  "6xctk_ro",
  "__13",
  "7f37tv",
  "m",
  "ns216fj4",
  "0tr6vfjmf",
  "9c5nkkfqz",
  "8ut",
  "v5l2py",
  "f6cc0skn",
  "g",
  "nfl",
  "gv",
  "o63m4matw",
  "rbe72xu",
  "8m3jfsh",
  "ox7",
  "zkwn",
  "yel",
  "bthp",
  "v0nddrnu",
  "na_of8p5",
  "47l7x",
  "9",
  "2",
  "u1zeflu",
  "ig9x5",
  "byly",
  "idylxf",
  "prit",
  "4",
  "10wdar",
  "5",
  "mp64l6aeg",
  "h",
  "dtsyd6c8",
  "p_",
  "edevfgc",
  "qfg_16c",
  "43hyy7jm",
  "l5_jmnd",
  "6tzb2",
  "b_5das",
  "ixn2bi",
  "7mzrn",
  "no5cagzd",
  "1",
  "lq15",
  "qd2ck_3",
  "g51mlc",
  "ueu9v1s",
  "gt4ew15",
  "s3",
  "zdfc2x",
  "naeffcwv",
  "pgcaeegxb",
  "ra14g",
  "14uxp30g2",
  "d4",
  "2b",
  "lll",
  "fwco",
  "ag2bzdw",
  "0qxn50",
  "ait",
  "rx3707qpk",
  "7y",
  "s",
  "zeht3czyu",
  "htg",
  "2cv9",
  "v21jx1yy2",
  "h1nwmo",
  "xnjl4o",
  "xja3na",
  "mp1uvc",
  "593zbjpa",
  "x_ltdwsr",
  "lux",
  "k4bf",
  "fg",
  "v32hxt",
  "11c",
  "6fv",
  "ubnigfl1h",
  "0tdgsfpvs",
  "cf",
  "cs",
  "id",
  "54m6gxapj",
  "egtry",
  "f8bvn",
  "s6",
  "3e",
  "4sj8czc3q",
  "m_w1c7l",
  "b85i1",
  "3994j6hv",
  "cn9hm",
  "x9zaahz",
  "w4jp9",
  "myb1j",
  "od",
]

# The first 60 non-negative integers that the same generator produced next.
const naturals = [
  "78898",
  "18903",
  "61359",
  "36687",
  "45289",
  "89542",
  "57096",
  "39059",
  "24745",
  "21808",
  "69831",
  "86920",
  "79170",
  "68773",
  "89670",
  "20998",
  "18534",
  "89875",
  "47550",
  "44392",
  "66505",
  "23932",
  "34931",
  "5192",
  "88435",
  "6617",
  "79726",
  "46016",
  "41963",
  "8253",
  "7027",
  "62742",
  "48201",
  "8801",
  "34312",
  "57833",
  "14489",
  "43813",
  "71601",
  "49540",
  "49873",
  "54754",
  "73149",
  "15415",
  "83177",
  "79778",
  "1643",
  "23187",
  "58679",
  "87275",
  "20284",
  "30608",
  "88605",
  "25473",
  "26238",
  "30359",
  "81912",
  "46607",
  "30982",
  "36716",
]

# For each ord_mixed case, the subscripts inserted, then deleted, then inserted again, as random.Random(100 + N)
# produced them.
const mixed_orders = [
  {
    first: [
      "3426",
      "gf",
      "600",
      "356",
      "adf",
      "1370",
      "df",
      "3056",
      "gx",
      "2772",
      "4930",
      "-254",
      "zc",
      "-86",
      "xg",
      "4237",
      "z",
      "4769",
      "ezfyf",
      "2673",
      "abeg",
      "3283",
      "xzeca",
      "cae",
      "a",
      "ey",
      "zffxab",
      "4003",
      "4579",
      "2893",
      "g",
      "zx",
      "x",
      "3581",
      "d",
      "ba",
      "4954",
      "1761",
      "2993",
      "3192",
      "2515",
      "dzzeg",
      "1409",
      "2983",
      "bddage",
      "2194",
      "-87",
      "edgab",
      "4976",
      "abzffx",
      "1209",
      "ycc",
      "gcggx",
      "1018",
      "yebxc",
      "4487",
      "2164",
      "611",
      "1527",
      "3455",
      "2579",
      "b",
      "3317",
      "4336",
      "570",
      "byz",
      "cy",
      "1094",
      "zgb",
      "fbxe",
    ],
    gone: [
      "cy",
      "4954",
      "2515",
      "dzzeg",
      "1094",
      "3581",
      "-86",
      "4930",
      "1409",
      "2673",
      "4579",
      "x",
      "byz",
      "xg",
      "2164",
      "4237",
      "3283",
      "2772",
      "ey",
      "g",
      "2893",
      "gcggx",
      "ycc",
      "xzeca",
      "b",
      "-254",
      "611",
      "yebxc",
      "3192",
      "4487",
    ],
    later: [
      "2553",
      "-184",
      "625",
      "724",
      "126",
      "yxd",
      "3847",
      "-60",
      "bcazd",
      "-211",
      "2707",
      "e",
      "2198",
      "xzdfbc",
      "4771",
      "1272",
      "1368",
      "949",
      "adyc",
      "4611",
      "y",
      "2571",
      "3772",
      "2825",
      "3270",
      "1878",
      "2107",
      "2910",
      "-75",
      "yc",
      "3107",
      "2586",
      "4749",
      "1452",
      "dgaxf",
      "3787",
      "104",
      "aez",
      "4766",
      "ygf",
      "733",
      "xgz",
      "3788",
      "dcbdb",
      "1992",
      "fg",
      "exffb",
      "4711",
      "edg",
      "-263",
      "begxye",
      "yaxecb",
      "3719",
      "dybfzc",
      "agfgc",
      "dzbx",
      "-288",
      "-224",
      "4615",
      "1320",
    ],
  },
  {
    first: [
      "1295",
      "fxayd",
      "xdf",
      "e",
      "427",
      "4101",
      "3564",
      "gg",
      "3223",
      "1434",
      "4819",
      "eggdgb",
      "3127",
      "3501",
      "475",
      "-121",
      "2645",
      "4323",
      "g",
      "238",
      "fzxc",
      "3881",
      "1184",
      "abbazf",
      "3323",
      "z",
      "ccdy",
      "842",
      "928",
      "gba",
      "2570",
      "1277",
      "2383",
      "961",
      "1374",
      "3995",
      "dbe",
      "aa",
      "xzafd",
      "dyzy",
      "-149",
      "ffg",
      "145",
      "bdcbc",
      "2730",
      "1358",
      "fyydcx",
      "2307",
      "2166",
      "gd",
      "2132",
      "az",
      "xxaeyd",
      "zaag",
      "ezcxaa",
      "zbb",
      "fybc",
      "3117",
      "-248",
      "1475",
      "bddcc",
      "dxcad",
      "ydbzya",
      "3865",
      "xcbba",
      "4375",
      "zbegc",
      "b",
      "1626",
      "2881",
    ],
    gone: [
      "1358",
      "e",
      "abbazf",
      "zaag",
      "-149",
      "dbe",
      "2307",
      "xcbba",
      "3881",
      "3865",
      "1434",
      "ccdy",
      "145",
      "2383",
      "961",
      "2132",
      "475",
      "842",
      "1626",
      "fxayd",
      "238",
      "b",
      "3127",
      "-121",
      "dxcad",
      "4819",
      "427",
      "gd",
      "4101",
      "3117",
    ],
    later: [
      "cfad",
      "1678",
      "1341",
      "4601",
      "3296",
      "1286",
      "d",
      "15",
      "4006",
      "2773",
      "4555",
      "zfxzea",
      "2172",
      "-128",
      "66",
      "afad",
      "727",
      "2906",
      "cgxefd",
      "gcc",
      "3697",
      "1593",
      "4005",
      "4045",
      "-213",
      "exfz",
      "2689",
      "cx",
      "bzxb",
      "x",
      "2532",
      "by",
      "yyggca",
      "4486",
      "1094",
      "996",
      "4307",
      "zzdyz",
      "4282",
      "3601",
      "907",
      "2198",
      "1220",
      "3178",
      "187",
      "311",
      "1167",
      "f",
      "1886",
      "4890",
      "3054",
      "1325",
      "4458",
      "2850",
      "4396",
      "2041",
      "3159",
      "ca",
      "4023",
      "1179",
    ],
  },
  {
    first: [
      "4745",
      "4241",
      "cgezg",
      "54",
      "zycgx",
      "748",
      "133",
      "zxydy",
      "3720",
      "xbdzbf",
      "1293",
      "4639",
      "2963",
      "1068",
      "288",
      "4872",
      "746",
      "3309",
      "fxy",
      "4825",
      "dgddz",
      "4147",
      "fyagb",
      "eb",
      "gegcd",
      "1267",
      "yg",
      "4615",
      "1583",
      "1679",
      "930",
      "933",
      "1940",
      "3347",
      "1692",
      "2133",
      "daxdxz",
      "debcgx",
      "1786",
      "1493",
      "3197",
      "cb",
      "bcec",
      "d",
      "cx",
      "xbfy",
      "3415",
      "ae",
      "2001",
      "xd",
      "4272",
      "aeyx",
      "4601",
      "1779",
      "1208",
      "bbbdc",
      "cgdgcf",
      "fex",
      "3661",
      "baff",
      "427",
      "3431",
      "x",
      "625",
      "yaa",
      "gaxdxg",
      "defced",
      "debbye",
      "3910",
      "ba",
    ],
    gone: [
      "aeyx",
      "bcec",
      "bbbdc",
      "54",
      "xd",
      "fex",
      "1779",
      "1208",
      "cgdgcf",
      "2963",
      "ba",
      "zxydy",
      "4872",
      "4825",
      "1267",
      "133",
      "933",
      "3415",
      "4615",
      "1786",
      "d",
      "3197",
      "288",
      "427",
      "cx",
      "daxdxz",
      "3431",
      "1679",
      "1583",
      "1692",
    ],
    later: [
      "ddzea",
      "zgzd",
      "cgxyay",
      "2018",
      "3987",
      "3139",
      "2988",
      "g",
      "2703",
      "b",
      "2358",
      "yacd",
      "1665",
      "ycy",
      "3816",
      "4580",
      "3160",
      "4773",
      "eeb",
      "ef",
      "2691",
      "466",
      "4989",
      "1688",
      "2660",
      "3004",
      "957",
      "-234",
      "4271",
      "-9",
      "zddagx",
      "cbzyz",
      "3691",
      "azcd",
      "gd",
      "cxffby",
      "769",
      "307",
      "bafzge",
      "2409",
      "cdfed",
      "2304",
      "ez",
      "gffz",
      "zex",
      "gagba",
      "fxya",
      "1466",
      "yz",
      "3386",
      "1025",
      "712",
      "zxxb",
      "1926",
      "1418",
      "3105",
      "2845",
      "3643",
      "297",
      "yx",
    ],
  },
  {
    first: [
      "dbzb",
      "fbxb",
      "4477",
      "a",
      "578",
      "yecgz",
      "dzzd",
      "1359",
      "4765",
      "1755",
      "yx",
      "3988",
      "3645",
      "gy",
      "519",
      "2551",
      "437",
      "717",
      "bgeay",
      "4785",
      "3338",
      "229",
      "64",
      "2123",
      "dzdzd",
      "2864",
      "391",
      "axxf",
      "891",
      "edy",
      "3435",
      "1183",
      "2677",
      "4589",
      "4733",
      "xfcfba",
      "cgge",
      "zyf",
      "1886",
      "2974",
      "fgcc",
      "3336",
      "zyzabx",
      "cdz",
      "2785",
      "azy",
      "4736",
      "888",
      "94",
      "edegb",
      "zxed",
      "4434",
      "4536",
      "bfe",
      "yebxxg",
      "e",
      "801",
      "bzdfe",
      "2772",
      "723",
      "2270",
      "ecxffe",
      "2973",
      "ecx",
      "3990",
      "3347",
      "eacxcg",
      "1896",
      "fgbefb",
      "yaaxyd",
    ],
    gone: [
      "axxf",
      "3645",
      "391",
      "bgeay",
      "2123",
      "yaaxyd",
      "gy",
      "ecxffe",
      "eacxcg",
      "578",
      "3990",
      "2974",
      "zxed",
      "cgge",
      "519",
      "edy",
      "bzdfe",
      "4765",
      "3988",
      "801",
      "1359",
      "4785",
      "fbxb",
      "2864",
      "zyzabx",
      "891",
      "a",
      "2772",
      "2551",
      "717",
    ],
    later: [
      "-139",
      "572",
      "azefcd",
      "3061",
      "ez",
      "4540",
      "fbce",
      "2466",
      "3354",
      "ezeced",
      "xzzxzy",
      "1490",
      "696",
      "4086",
      "870",
      "fx",
      "1649",
      "2882",
      "1669",
      "3999",
      "833",
      "agzz",
      "3250",
      "xg",
      "3316",
      "-262",
      "622",
      "dza",
      "4336",
      "-109",
      "2726",
      "3090",
      "2201",
      "2445",
      "cgx",
      "3997",
      "1157",
      "3016",
      "160",
      "bcx",
      "gggcaz",
      "zfazgd",
      "4674",
      "4934",
      "ycbb",
      "2765",
      "4601",
      "zbgcf",
      "yfcycy",
      "4578",
      "xabec",
      "1049",
      "-70",
      "3163",
      "2743",
      "3388",
      "1773",
      "zfz",
      "88",
      "3960",
    ],
  },
  {
    first: [
      "dg",
      "724",
      "c",
      "904",
      "2400",
      "198",
      "egfzc",
      "axxy",
      "1172",
      "b",
      "715",
      "ygf",
      "zyd",
      "a",
      "yxcd",
      "yc",
      "2800",
      "3486",
      "4818",
      "209",
      "-220",
      "1696",
      "3564",
      "gyxydg",
      "-96",
      "xyyaza",
      "-114",
      "3668",
      "1698",
      "4714",
      "z",
      "ba",
      "1430",
      "fycd",
      "1428",
      "zb",
      "agydyy",
      "dxab",
      "zbg",
      "284",
      "agdg",
      "xebyc",
      "27",
      "xa",
      "1913",
      "-59",
      "4024",
      "3693",
      "aea",
      "2435",
      "4139",
      "2718",
      "258",
      "2346",
      "xgyd",
      "cz",
      "567",
      "869",
      "ezdd",
      "y",
      "ccdaf",
      "-294",
      "zxcdby",
      "cae",
      "zacgb",
      "bg",
      "1705",
      "yd",
      "xeg",
      "xax",
    ],
    gone: [
      "869",
      "c",
      "a",
      "1430",
      "-114",
      "yd",
      "axxy",
      "agdg",
      "1705",
      "2718",
      "xax",
      "zxcdby",
      "zbg",
      "-220",
      "-294",
      "gyxydg",
      "715",
      "zacgb",
      "284",
      "ccdaf",
      "y",
      "3668",
      "yxcd",
      "4714",
      "1913",
      "-96",
      "ba",
      "zb",
      "1428",
      "bg",
    ],
    later: [
      "zagfy",
      "gb",
      "ycz",
      "-179",
      "4235",
      "1951",
      "5",
      "3772",
      "341",
      "4602",
      "954",
      "fza",
      "fbd",
      "-254",
      "687",
      "436",
      "yabec",
      "d",
      "2685",
      "-81",
      "1202",
      "4210",
      "1616",
      "bfdbcz",
      "xbad",
      "eyzcx",
      "816",
      "azgdyc",
      "ef",
      "496",
      "4688",
      "1456",
      "3774",
      "byzd",
      "xbdbex",
      "gdc",
      "xefba",
      "750",
      "720",
      "2440",
      "394",
      "fzb",
      "gxxze",
      "3484",
      "855",
      "af",
      "4128",
      "fgfa",
      "357",
      "dxzexy",
      "zbe",
      "ybdag",
      "260",
      "2652",
      "4898",
      "xxgaec",
      "zgeb",
      "xbbzd",
      "2574",
      "axbf",
    ],
  },
  {
    first: [
      "zba",
      "4373",
      "1041",
      "cb",
      "cgz",
      "3471",
      "1561",
      "ze",
      "eafzb",
      "1220",
      "gyyzxz",
      "4533",
      "3985",
      "z",
      "2081",
      "cbyxg",
      "aydda",
      "fg",
      "4482",
      "1067",
      "b",
      "2212",
      "1681",
      "geb",
      "1069",
      "4802",
      "1712",
      "ddb",
      "yd",
      "ebx",
      "yxazc",
      "dz",
      "xfdfff",
      "2383",
      "bdd",
      "401",
      "d",
      "a",
      "2563",
      "f",
      "xxxxcx",
      "4865",
      "xcc",
      "278",
      "dgz",
      "gbyxxy",
      "2808",
      "4729",
      "zzxyz",
      "cabyyz",
      "axxgye",
      "3500",
      "3752",
      "4061",
      "1405",
      "2110",
      "2457",
      "3565",
      "4518",
      "3456",
      "ffbza",
      "2174",
      "ggxxeg",
      "zfzabx",
      "3566",
      "cxce",
      "1250",
      "1757",
      "4352",
      "71",
    ],
    gone: [
      "2212",
      "3565",
      "3752",
      "4061",
      "1067",
      "axxgye",
      "1681",
      "3566",
      "3500",
      "4533",
      "b",
      "4482",
      "2383",
      "2457",
      "ffbza",
      "1712",
      "ebx",
      "xfdfff",
      "geb",
      "fg",
      "zba",
      "4802",
      "3985",
      "zzxyz",
      "4373",
      "zfzabx",
      "cgz",
      "bdd",
      "eafzb",
      "1561",
    ],
    later: [
      "-24",
      "3554",
      "1127",
      "1162",
      "-277",
      "xedf",
      "yefxc",
      "3600",
      "2273",
      "dfebxf",
      "2895",
      "1214",
      "cgf",
      "2845",
      "2884",
      "3154",
      "4739",
      "734",
      "1388",
      "4522",
      "e",
      "712",
      "2335",
      "1406",
      "543",
      "xazgy",
      "3807",
      "1978",
      "y",
      "783",
      "-135",
      "xdgd",
      "4741",
      "4718",
      "4851",
      "3974",
      "x",
      "fabgf",
      "ye",
      "zxycce",
      "4754",
      "239",
      "ecfxc",
      "gg",
      "gedz",
      "2717",
      "4075",
      "3376",
      "yzcdag",
      "c",
      "1893",
      "beydyz",
      "1532",
      "4499",
      "edagd",
      "3332",
      "gez",
      "3254",
      "g",
      "4815",
    ],
  },
]

# A case that runs one program text: `pre`, then the program, then `post`. `binary` replaces `stdin` for input that
# is not valid UTF-8.
pure c(
  name: Str,
  prog: Str,
  stdin = "",
  binary = b"",
  files: List[File] = [],
  pre: List[Str] = [],
  post: List[Str] = [],
  environment: List[Variable] = [],
  dirs: List[Str] = [],
  modes: List[Mode] = [],
  links: List[Link] = [],
) -> Case {
  let input = if binary.is_empty() { bytes.from_text(stdin) } else { binary }
  {
    name,
    args: [@pre, prog, @post],
    stdin: input,
    files,
    modes,
    links,
    dirs,
    env: environment,
    xsh: [],
    loose: [],
    reason: "",
  }
}

# A case with a whole argument vector.
pure r(
  name: Str,
  args: List[Str],
  stdin = "",
  files: List[File] = [],
  environment: List[Variable] = [],
  dirs: List[Str] = [],
) -> Case {
  let row = c(name, "", stdin:, files:, environment:, dirs:)
  {...row, args}
}

# The cases of `rows`, with their names prefixed.
pure family(prefix: Str, rows: List[Case]) -> List[Case] {
  [{...row, name: f"{prefix}_{row.name}"} for row in rows]
}

pure repeated(piece: Str, count: Int) -> Str {
  [piece for _ in range(count)].join("")
}

pure printf_program(format: Str, args: List[Str]) -> Str {
  let rest = [f", {arg}" for arg in args].join("")
  "BEGIN { printf \"" + format + "\\n\"" + rest + " }"
}

pure rx_program(pattern: Str) -> Str {
  let body = pattern.replace("/", with: r"\/")
  "BEGIN { RS = \"\\n\" } $0 ~ /" + body + "/ { n++; printf \"%d:%s\\n\", NR, $0 } END { print n + 0 }"
}

# Subscript order of for-in loops follows the hash tables GNU awk keeps.
pure order_case(name: Str, keys: List[Str], deletes: List[Str] = []) -> Case {
  var program = f"BEGIN {{ n = split(\"{keys.join(" ")}\", k, \" \"); for (i = 1; i <= n; i++) a[k[i]]"
  if ! deletes.is_empty() {
    program += f"; m = split(\"{deletes.join(" ")}\", d, \" \"); for (i = 1; i <= m; i++) delete a[d[i]]"
  }

  program += "; for (x in a) printf \"%s \", x; print \"\" }"
  c(f"ord_{name}", program)
}

pure mixed_order_program(first: List[Str], gone: List[Str], later: List[Str]) -> Str {
  let insert = f"n = split(\"{first.join(" ")}\", k, \" \"); for (i = 1; i <= n; i++) a[k[i]]"
  let removal = f"m = split(\"{gone.join(" ")}\", d, \" \"); for (i = 1; i <= m; i++) delete a[d[i]]"
  let again = f"p = split(\"{later.join(" ")}\", l, \" \"); for (i = 1; i <= p; i++) a[l[i]]"
  f"BEGIN {{ {insert}; {removal}; {again}; for (x in a) printf \"%s \", x; print \"\" }}"
}

pure refused(option: Str) -> Str {
  f"awk: fatal: option `--{option}' is not supported\n"
}

# Patterns, ranges, BEGIN and END
pure patterns() -> List[Case] {
  var out: List[Case] = []
  out += family(
    "pat",
    [
      c("empty_program", "", text),
      c("begin_only_no_input", "BEGIN { print \"b\" }", text),
      c("end_only_nr", "END { print NR, $0 }", text),
      c("end_keeps_last_record", "END { print $0, NF }", text),
      c("two_begin", "BEGIN { print 1 } BEGIN { print 2 }"),
      c("two_end", "END { print 1 } END { print 2 }", "x\n"),
      c("regex_only", "/o/", text),
      c("not_regex", "!/o/", text),
      c("expr_only", "NF > 3", text),
      c("nr_pattern", "NR == 2", text),
      c("string_pattern_nonempty", "\"a\"", "x\ny\n"),
      c("string_pattern_empty", "\"\"", "x\ny\n"),
      c("zero_pattern", "0", "x\n"),
      c("number_string_pattern", "$1", "0\n1\nabc\n\n0.0\n 0\n+0\n"),
      c("range_basic", "/two/,/last/", text),
      c("range_same_line", "/a/,/a/", "a\nb\na\na\nb\n"),
      c("range_never_closes", "/two/,/nomatch/", text),
      c("range_nr", "NR==2,NR==3 { print NR \": \" $0 }", text),
      c("range_restart", "/x/,/y/ { print }", "x\ny\nz\nx\nq\ny\nx\n"),
      c("two_ranges", "/a/,/b/ { print \"1:\" $0 } /b/,/c/ { print \"2:\" $0 }", "a\nb\nc\nd\n"),
      c("range_with_next", "/a/,/b/ { next } { print }", "x\na\nm\nb\nz\n"),
      c("pattern_comma_only_start", "/x/,", "x\n"),
      c("compound_pattern", "$1 > 3 && $2 < 20", nums),
      c("or_pattern", "$1 == 4 || $3 == 30", nums),
      c("regex_match_op", "$1 ~ /^[0-9]+$/ { print \"num\", $1 }", "12\nab\n3x\n"),
      c("regex_nomatch_op", "$1 !~ /a/", "ba\nbc\n"),
      c("regex_as_value", "{ x = /o/; print x }", "one\ntwo\nabc\n"),
      c("begin_getline_then_main", "BEGIN { getline; print \"first:\", $0 } { print \"rest:\", $0 }", "a\nb\nc\n"),
      c("begin_then_end_no_main", "BEGIN { print \"x\" } END { print NR }", "a\nb\n"),
      c("exit_in_begin_runs_end", "BEGIN { exit } END { print \"end\" }", "a\n"),
      c("exit_code_in_begin", "BEGIN { exit 3 }"),
      c("exit_code_main", "{ exit 4 } END { print \"e\" }", "a\nb\n"),
      c("exit_end_overrides", "BEGIN { exit 1 } END { exit 5 }"),
      c("exit_end_noarg_keeps", "BEGIN { exit 6 } END { exit }"),
      c("exit_expr", "BEGIN { exit 2+3 }"),
      c("exit_string", "BEGIN { exit \"7\" }"),
      c("exit_negative", "BEGIN { exit -1 }"),
      c("exit_large", "BEGIN { exit 256 }"),
      c("exit_in_function", "function f() { exit 9 } BEGIN { f(); print \"no\" } END { print \"end\" }"),
      c("next_skips_rest", "NR==1 { next } { print }", text),
      c("next_in_function", "function f() { next } /a/ { f() } { print }", "a\nb\n"),
      c(
        "nextfile_basic",
        "FNR==2 { nextfile } { print FILENAME \":\" $0 }",
        post: [
          "@DIR@/a",
          "@DIR@/b",
        ],
        files: [
          {
            name: "a",
            text: "a1\na2\na3\n",
          },
          {
            name: "b",
            text: "b1\nb2\n",
          },
        ],
      ),
      c(
        "nextfile_in_function",
        "function f() { nextfile } { f(); print }",
        post: [
          "@DIR@/a",
        ],
        files: [
          {
            name: "a",
            text: "a1\na2\n",
          },
        ],
      ),
      c("getline_bare_updates_nr", "NR==1 { getline; print NR, $0 }", "a\nb\nc\n"),
      c("assign_pattern", "x = $1 { print x }", "0\n3\nab\n"),
      c("pattern_regex_newline_sep", "/a/\n/b/", "a\nb\nc\n"),
      c("pattern_and_action_semicolon", "/a/ { print \"A\" }; /b/ { print \"B\" }", "a\nb\n"),
      c("action_on_next_line_is_new_rule", "/a/\n{ print \"all\" }", "a\nb\n"),
      c("comment_everywhere", "# c1\nBEGIN { # c2\n print 1 # c3\n}\n# c4\n"),
      c("semicolon_rules", "BEGIN { print 1 };;; BEGIN { print 2 }"),
    ],
  )
  out
}

# Fields, NF, $0 and OFS
pure fields() -> List[Case] {
  var out: List[Case] = []
  out += family(
    "fld",
    [
      c("default_split", "{ print $2 }", "  a   b\tc \n"),
      c("tabs_newlines", "{ print NF, $1 }", "a\tb  c\n"),
      c("nf_value", "{ print NF }", text),
      c("nf_assign_shrink", "{ NF = 2; print; print NF }", "a b c d\n"),
      c("nf_assign_grow", "{ NF = 5; print; print NF }", "a b\n"),
      c("nf_assign_grow_ofs", "BEGIN { OFS = \"-\" } { NF = 4; print }", "a b\n"),
      c("nf_assign_zero", "{ NF = 0; print \"[\" $0 \"]\" }", "a b\n"),
      c("nf_decrement", "{ NF--; print }", "a b c\n"),
      c("nf_increment_field", "{ $(NF+1) = \"new\"; print; print NF }", "a b\n"),
      c("field_beyond_nf", "{ $7 = \"x\"; print; print NF }", "a b\n"),
      c("field_assign_rebuilds", "BEGIN { OFS = \":\" } { $1 = $1; print }", "a  b   c\n"),
      c("field_assign_no_rebuild_before", "BEGIN { OFS = \":\" } { print }", "a  b   c\n"),
      c("ofs_change_after_assign", "{ $1 = $1; OFS = \"-\"; print; $1 = $1; print }", "a b c\n"),
      c("assign_dollar0", "{ $0 = \"x y z\"; print NF, $2 }", "a\n"),
      c("assign_dollar0_in_end", "END { $0 = \"p q\"; print NF, $1 }", "a\n"),
      c("dollar0_mod_updates_fields", "{ $0 = toupper($0); print $1 }", "abc def\n"),
      c("field_zero_after_field_edit", "{ $2 = \"X\"; print $0; print $1 }", "a b c\n"),
      c("negative_field", "{ print $(-1) }", "a\n"),
      c("nf_negative_assign", "{ NF = -1 }", "a\n"),
      c("dollar_nf", "{ print $NF }", "a b c\n"),
      c("dollar_nf_minus", "{ print $(NF-1), $NF-1 }", "a b 5\n"),
      c("dollar_incr", "{ print $1++, $1; print ++$2, $2 }", "3 4\n"),
      c("dollar_expr_float", "{ print $1.9, $(1.9) }", "a b c\n"),
      c("dollar_string_index", "{ print $\"2\" }", "a b c\n"),
      c("dollar_var_index", "{ i = 2; print $i, $i+1 }", "a 5 c\n"),
      c("empty_record_nf", "{ print NF }", "\n\n"),
      c("assign_field_numeric_string", "{ $2 = 0.1 + 0.2; print }", "a b\n"),
      c("convfmt_in_field_assign", "BEGIN { CONVFMT = \"%.2g\" } { $2 = 3.14159; print }", "a b\n"),
      c("field_numeric_compare", "{ print ($1 < $2) }", "10 9\nabc abd\n10 abc\n1e1 10\n0x10 16\n"),
      c("field_leading_space_numeric", "{ print ($1 == 5) }", " 5 \n"),
      c("field_nf_in_begin", "BEGIN { print NF, $0, $1 }"),
      c("nf_in_end_after_input", "END { print NF }", "a b c\n"),
      c("long_record", "{ print NF, length($0) }", ["w" for _ in range(2000)].join(" ") + "\n"),
      c("many_fields_assign", "{ $2000 = \"z\"; print NF; print length($0) }", "a\n"),
      c("set_dollar0_resets_nf_var", "{ $0 = \"a b c d e\"; print NF; NF = 2; print $0 }", "x\n"),
      c("print_modified_nf_field", "{ $3 = \"\"; print; print NF }", "a b c d\n"),
      c("getline_var_keeps_fields", "NR==1 { getline x; print $0 \"|\" x \"|\" NF }", "a b\nc d e\n"),
      c("fields_utf8", "{ print length($1), substr($1, 2, 1), toupper($2) }", "héllo wörld\n"),
      c("dollar_0_numeric_string", "{ print ($0 == 5), ($0 < 10) }", "5.0\n"),
      c("field_assign_nonnumeric_then_arith", "{ $1 = \"3x\"; print $1 + 1 }", "a\n"),
    ],
  )
  out
}

# Field separators
pure field_separators() -> List[Case] {
  var out: List[Case] = []
  out += family(
    "fs",
    [
      c("comma_opt", "{ print $2, NF }", csv_text, pre: ["-F,"]),
      c("comma_sep_opt_arg", "{ print $2, NF }", csv_text, pre: ["-F", ","]),
      c("tab_literal", "{ print $2 }", "a b\tc d\te\n", pre: ["-F", "\t"]),
      c("t_means_tab", "{ print $2 }", "a b\tc d\te\n", pre: ["-Ft"]),
      c("t_arg_means_tab", "{ print $2 }", "a b\tc d\te\n", pre: ["-F", "t"]),
      c("tt_not_tab", "{ print $2 }", "attb\n", pre: ["-Ftt"]),
      c("space_opt", "{ print $2 }", "  a   b \n", pre: ["-F", " "]),
      c("single_space_bracket", "{ print NF, $2 }", "a  b\n", pre: ["-F", "[ ]"]),
      c("pipe_literal", "{ print $2 }", "a|b|c\n", pre: ["-F|"]),
      c("escaped_pipe_regex", "{ print $2 }", "a|b|c\n", pre: ["-F", r"\|"]),
      c("dot_literal_single", "{ print $2 }", "a.b.c\n", pre: ["-F."]),
      c("star_single", "{ print $2 }", "a*b*c\n", pre: ["-F*"]),
      c("plus_single", "{ print $2 }", "a+b+c\n", pre: ["-F+"]),
      c("question_single", "{ print $2 }", "a?b?c\n", pre: ["-F?"]),
      c("caret_single", "{ print $2 }", "a^b^c\n", pre: ["-F^"]),
      c("dollar_single", "{ print $2 }", "a\$b\$c\n", pre: ["-F$"]),
      c("backslash_single", "{ print $2 }", "a\\b\\c\n", pre: ["-F\\\\"]),
      c("bracket_class", "{ print $2 }", "a1b22c\n", pre: ["-F", "[0-9]+"]),
      c("regex_alternation", "{ print $2, $3 }", "a--b::c\n", pre: ["-F", "--|::"]),
      c("regex_anchored_start", "{ print NF }", "abab\n", pre: ["-F", "^a"]),
      c("regex_nonmatching", "{ print NF }", "abc\n", pre: ["-F", "x+"]),
      c("empty_fs_chars", "{ print NF, $2 }", "abc\n", pre: ["-F", ""]),
      c("fs_empty_in_begin", "BEGIN { FS = \"\" } { print NF, $1, $3 }", "héy\n"),
      c("fs_assign_applies_next_record", "{ FS = \":\"; print $1 }", "a:b c:d\ne:f g:h\n"),
      c("fs_assign_in_begin", "BEGIN { FS = \":\" } { print $2 }", "a:b\n"),
      c("fs_v_option", "{ print $2 }", "a:b\n", pre: ["-v", "FS=:"]),
      c("fs_regex_spaces", "{ print NF }", "a   b    c\n", pre: ["-F", " +"]),
      c("fs_regex_leading", "{ print NF, \"[\" $1 \"]\" }", "  a b\n", pre: ["-F", " +"]),
      c("fs_trailing_sep", "{ print NF }", "a,b,\n", pre: ["-F,"]),
      c("fs_leading_sep", "{ print NF, \"[\" $1 \"]\" }", ",a\n", pre: ["-F,"]),
      c("fs_only_sep", "{ print NF }", ",\n", pre: ["-F,"]),
      c("fs_empty_record", "{ print NF }", "\n", pre: ["-F,"]),
      c("fs_escape_x", "{ print $1 }", "a!b\n", pre: ["-F", r"\x21"]),
      c("fs_escape_octal", "{ print $1 }", "a!b\n", pre: ["-F", r"\041"]),
      c("fs_tab_escape", "{ print $2 }", "a\tb\n", pre: ["-F", r"\t"]),
      c("fs_regex_dollar", "{ print NF }", "a\n", pre: ["-F", "x$"]),
      c(
        "fs_with_newline_in_paragraph",
        "BEGIN { RS = \"\"; FS = \",\" } { print NF; for (i = 1; i <= NF; i++) print i \":\" $i }",
        "a,b\nc,d\n\ne\n",
      ),
      c("fs_default_paragraph_newline", "BEGIN { RS = \"\" } { print NF; print $3 }", "a b\nc d\n\ne f\n"),
      c("fs_single_char_paragraph_newline_also", "BEGIN { RS = \"\"; FS = \":\" } { print NF }", "a:b\nc:d\n"),
      c("fs_tab_default_ws_not_tab_only", r"""BEGIN { FS = "\t" } { print NF, $2 }""", "a b\tc\n"),
      c("fs_dash_regex_empty_match", "{ print $1 \"-\" $2 \"=\" $3 \"*\" $4 }", "foo--bar\n", pre: ["-F", "-*"]),
      c("fs_equals_plus", "{ print $NF }", "a=====123=\n", pre: ["-F", "=+"]),
      c("fs_double_dash", "{ print NF, length($NF) }", "a--\na--b--\n", pre: ["-F--"]),
      c("fs_case_sensitive", "{ print $2 }", "aXbxc\n", pre: ["-Fx"]),
      c("fs_utf8_char", "{ print $2 }", "a→b→c\n", pre: ["-F→"]),
      c("fs_dollar_var_inside_split_fs", "{ n = split($0, a, FS); print n, a[2] }", "a:b:c\n", pre: ["-F:"]),
      c("fs_split_default_uses_fs_current", "BEGIN { FS = \",\"; n = split(\"a,b c\", a); print n, a[1] }"),
      c("fs_space_class", "{ print NF }", "a\tb\n", pre: ["-F", "[[:space:]]"]),
      c("fs_unicode_space_not_ws", "{ print NF }", "a\u{a0}b c\n"),
    ],
  )
  out
}

# Records and RS
pure records() -> List[Case] {
  var out: List[Case] = []
  out += family(
    "rs",
    [
      c("default", "{ print NR \":\" $0 }", "a\nb\n"),
      c("no_trailing_newline", "{ print NR \":\" $0 }", "a\nb"),
      c("only_newlines", "{ print NR \":\" length($0) }", "\n\n\n"),
      c("empty_input", "{ print } END { print NR }", ""),
      c("crlf_kept", "{ print length($0) }", "ab\r\ncd\r\n"),
      c("single_char", "BEGIN { RS = \";\" } { print NR \":\" $0 }", "a;b;c\n"),
      c("single_char_trailing", "BEGIN { RS = \";\" } { print NR \":\" $0 }", "a;b;"),
      c("single_char_adjacent", "BEGIN { RS = \";\" } { print NR \":[\" $0 \"]\" }", "a;;b"),
      c("single_char_newline_is_data", r"""BEGIN { RS = "x" } { gsub(/\n/, "N"); print }""", "a\nbxc\nd\n"),
      c("paragraph", "BEGIN { RS = \"\" } { print NR \":\" $0 \"|\" NF }", "a b\nc\n\nd\n"),
      c("paragraph_leading_newlines", "BEGIN { RS = \"\" } { print NR \":\" $0 }", "\n\n\na\n\n\n\nb\n\n\n"),
      c("paragraph_trailing_single_newline", "BEGIN { RS = \"\" } { print NR \":\" $0 \"|\" }", "a\nb\n"),
      c("paragraph_no_newline", "BEGIN { RS = \"\" } { print NR \":\" $0 \"|\" }", "a\nb"),
      c("paragraph_only_newlines", "BEGIN { RS = \"\" } END { print NR }", "\n\n\n"),
      c("paragraph_fields_newline_sep", "BEGIN { RS = \"\" } { print NF; print $NF }", "a b\nc d\n"),
      c("paragraph_ofs_ors", r"""BEGIN { RS = ""; ORS = "|\n"; OFS = "-" } { $1 = $1; print }""", "a b\nc\n\nd\n"),
      c("regex_rs", "BEGIN { RS = \"[0-9]+\" } { print NR \":\" $0 }", "a1b22c333d"),
      c("regex_rs_rt", "BEGIN { RS = \"[0-9]+\" } { print NR \":\" $0 \"|\" RT }", "a1b22c333d\n"),
      c("regex_rs_two_char", "BEGIN { RS = \"ab\" } { print NR \":\" $0 }", "1ab2ab3\n"),
      c("rs_newline_explicit", r"""BEGIN { RS = "\n" } { print NR ":" $0 }""", "a\nb\n"),
      c("rs_change_mid_input", "NR == 1 { RS = \";\" } { print NR \":\" $0 }", "a\nb;c;d\n"),
      c("rs_space", "BEGIN { RS = \" \" } { print NR \":\" $0 }", "a b c\n"),
      c("rs_case", "BEGIN { RS = \"x\" } { print $0 }", "aXbxc"),
      c("rs_alternation", "BEGIN { RS = \"a|b\" } { print NR \":\" $0 }", "1a2b3"),
      c("rt_default", "{ print \"[\" RT \"]\" }", "a\nb"),
      c("rs_dot_single", "BEGIN { RS = \".\" } { print NR \":\" $0 }", "a.b.c"),
      c("rs_star_single", "BEGIN { RS = \"*\" } { print NR \":\" $0 }", "a*b*c"),
      c("rs_zero_char_rs_pipe", "BEGIN { RS = \"|\" } { print NR \":\" $0 }", "a|b|c"),
      c(
        "nr_fnr_two_files",
        "{ print FILENAME, NR, FNR }",
        post: [
          "@DIR@/a",
          "@DIR@/b",
        ],
        files: [
          {
            name: "a",
            text: "1\n2\n",
          },
          {
            name: "b",
            text: "3\n4\n",
          },
        ],
      ),
      c("nr_assign", "NR == 2 { NR = 10 } { print NR, FNR }", "a\nb\nc\n"),
      c("fnr_assign", "{ FNR = 5; print FNR }", "a\nb\n"),
      c("nul_bytes", "{ print length($0) }", binary: b"a\0b\nc\n"),
      c("long_line", "{ print length($0) }", repeated("x", 100000) + "\n"),
      c("many_records", "END { print NR }", repeated("x\n", 5000)),
      c("ors_ofs", "BEGIN { ORS = \"|\"; OFS = \"-\" } { print $1, $2 }", "a b\nc d\n"),
      c("ors_printf_unaffected", r"""BEGIN { ORS = "|" } { printf "%s\n", $0 }""", "a\nb\n"),
    ],
  )
  out
}

# getline in all its forms
pure getline_forms() -> List[Case] {
  var out: List[Case] = []
  out += family(
    "get",
    [
      c("plain_in_main", "NR == 1 { r = getline; print r, $0, NR, FNR }", "a\nb\nc\n"),
      c("plain_at_eof", "END { r = getline; print r, $0 }", "a\nb\n"),
      c("plain_in_begin_consumes", "BEGIN { while ((getline) > 0) n++; print n, NR }", "a\nb\nc\n"),
      c("var_form", "{ r = getline x; print r, x, $0, NR }", "a\nb\nc\n"),
      c("var_form_fields_untouched", "{ getline x; print NF, $1 }", "a b\nc d e\n"),
      c("file_form", "BEGIN { while ((getline < \"f\") > 0) print \"got\", $0, NR }", files: file3),
      c("file_var_form", "BEGIN { while ((getline line < \"f\") > 0) print \"got\", line, NR }", files: file3),
      c("file_form_sets_nf", "BEGIN { getline < \"f\"; print NF, $0 }", files: [{name: "f", text: "a b c\n"}]),
      c("file_missing", "BEGIN { r = getline x < \"nonexist\"; print r }"),
      c("file_missing_loop_ends", "BEGIN { while ((getline x < \"nonexist\") > 0) n++; print n + 0 }"),
      c("file_directory", "BEGIN { r = getline x < \".\"; print r }"),
      c("file_second_read_continues", "BEGIN { getline a < \"f\"; getline b < \"f\"; print a, b }", files: file3),
      c("file_close_rereads", "BEGIN { getline a < \"f\"; close(\"f\"); getline b < \"f\"; print a, b }", files: file3),
      c("file_eof_then_minus", "BEGIN { while ((getline x < \"f\") > 0); print (getline x < \"f\") }", files: file3),
      c(
        "file_no_trailing_newline",
        "BEGIN { getline x < \"f\"; getline y < \"f\"; print x \"|\" y }",
        files: [
          {
            name: "f",
            text: "a\nb",
          },
        ],
      ),
      c(
        "file_uses_rs",
        "BEGIN { RS = \";\"; while ((getline x < \"f\") > 0) print \"[\" x \"]\" }",
        files: [
          {
            name: "f",
            text: "a;b;c\n",
          },
        ],
      ),
      c("file_does_not_touch_nr", "BEGIN { getline x < \"f\"; print NR, FNR }", files: file3),
      c("file_stdin_dash", "BEGIN { getline x < \"-\"; print \"[\" x \"]\" }", "from stdin\n"),
      c("file_dev_stdin", "BEGIN { getline x < \"/dev/stdin\"; print \"[\" x \"]\" }", "from stdin\n"),
      c("cmd_form", "BEGIN { \"echo hi there\" | getline; print $2, NF, NR }"),
      c("cmd_var_form", "BEGIN { \"echo hi there\" | getline x; print x, NR }"),
      c("cmd_loop", r"""BEGIN { while (("printf 'a\nb\nc\n'" | getline x) > 0) print "got", x }"""),
      c("cmd_status_zero_at_eof", "BEGIN { \"true\" | getline x; print (\"true\" | getline y) }"),
      c("cmd_close_rerun", "BEGIN { \"echo one\" | getline a; close(\"echo one\"); \"echo one\" | getline b; print a, b }"),
      c(
        "cmd_no_close_no_rerun",
        "BEGIN { \"echo one\" | getline a; r = (\"echo one\" | getline b); print a, r, \"[\" b \"]\" }",
      ),
      c("cmd_concatenated", "BEGIN { x = \"echo\"; x \" abc\" | getline y; print y }"),
      c("cmd_getline_compare", "BEGIN { while (\"echo a\" | getline > 0) print \"got\" }"),
      c("cmd_stderr_passthrough", "BEGIN { \"echo err 1>&2; echo out\" | getline x; print x }"),
      c("cmd_fails", "BEGIN { r = (\"exit 3\" | getline x); print r; print close(\"exit 3\") }"),
      c("cmd_with_main_input", "{ \"echo \" $1 | getline x; print x }", "a\nb\n"),
      c("cmd_nr_increments", "{ \"echo z\" | getline x; print NR }", "a\nb\n"),
      c("assign_arr_elem", "BEGIN { \"echo q\" | getline a[\"k\"]; print a[\"k\"] }"),
      c("assign_field", "BEGIN { $0 = \"a b c\"; \"echo Z\" | getline $2; print; print NF }"),
      c("precedence_concat", "BEGIN { \"echo \" \"a\" | getline x; print x }"),
      c("in_condition_loop_file", "BEGIN { f = \"f\"; while ((getline l < f) > 0) s = s l; print s }", files: file3),
      c(
        "unparenthesized_file_concat",
        "BEGIN { getline l < \"f\" \".x\"; print l }",
        files: [
          {
            name: "f",
            text: "A\n",
          },
          {
            name: "f.x",
            text: "B\n",
          },
        ],
      ),
      c("getline_returns_one", "BEGIN { print getline < \"f\" }", files: file3),
      c(
        "getline_var_numeric_string",
        "BEGIN { getline x < \"f\"; print (x == 10), (x < 9) }",
        files: [
          {
            name: "f",
            text: "10\n",
          },
        ],
      ),
      c("getline_field_numeric_string", "BEGIN { getline < \"f\"; print ($1 == 1.0) }", files: [{name: "f", text: "1\n"}]),
      c("bare_getline_updates_nf", "NR==1 { getline; print NF }", "a\nb c d\n"),
      c("getline_file_path_expression", "BEGIN { d = \".\"; while ((getline l < (d \"/f\")) > 0) print l }", files: file3),
    ],
  )
  out
}

# printf and sprintf conversions
pure printf_conversions() -> List[Case] {
  var out: List[Case] = []
  let conversions = [
    {name: "d", format: "%d", args: ["42"]},
    {name: "d_neg", format: "%d", args: ["-42"]},
    {name: "d_float", format: "%d", args: ["3.99"]},
    {name: "d_negfloat", format: "%d", args: ["-3.99"]},
    {name: "d_str", format: "%d", args: ["\"12abc\""]},
    {name: "d_big", format: "%d", args: ["2^31"]},
    {name: "d_big2", format: "%d", args: ["2^53"]},
    {name: "d_huge", format: "%d", args: ["2^64"]},
    {name: "d_neg_huge", format: "%d", args: ["-2^70"]},
    {name: "d_inf", format: "%d", args: ["log(0)"]},
    {name: "d_nan", format: "%d", args: ["-log(-1)"]},
    {name: "i", format: "%i", args: ["7"]},
    {name: "o", format: "%o", args: ["64"]},
    {name: "o_neg", format: "%o", args: ["-1"]},
    {name: "x", format: "%x", args: ["255"]},
    {name: "X", format: "%X", args: ["255"]},
    {name: "x_neg", format: "%x", args: ["-1"]},
    {name: "u", format: "%u", args: ["3"]},
    {name: "u_neg", format: "%u", args: ["-1"]},
    {name: "x_alt", format: "%#x", args: ["255"]},
    {name: "X_alt", format: "%#X", args: ["255"]},
    {name: "o_alt", format: "%#o", args: ["8"]},
    {name: "x_alt_zero", format: "%#x", args: ["0"]},
    {name: "c_num", format: "%c", args: ["65"]},
    {name: "c_str", format: "%c", args: ["\"hello\""]},
    {name: "c_zero", format: "%c", args: ["0"]},
    {name: "c_256", format: "%c", args: ["256"]},
    {name: "c_big", format: "%c", args: ["8364"]},
    {name: "c_utf8", format: "%c", args: ["\"éa\""]},
    {name: "c_empty", format: "%c", args: ["\"\""]},
    {name: "c_numstr", format: "%c", args: ["\"65\""]},
    {name: "c_neg", format: "%c", args: ["-1"]},
    {name: "c_float", format: "%c", args: ["65.7"]},
    {name: "s", format: "%s", args: ["\"str\""]},
    {name: "s_num", format: "%s", args: ["3.0"]},
    {name: "s_float", format: "%s", args: ["0.1"]},
    {name: "s_prec", format: "%.2s", args: ["\"hello\""]},
    {name: "s_width", format: "%8s", args: ["\"hi\""]},
    {name: "s_left", format: "%-8s|", args: ["\"hi\""]},
    {name: "s_width_prec", format: "%8.3s", args: ["\"hello\""]},
    {name: "s_utf8_width", format: "%5s", args: ["\"é\""]},
    {name: "s_utf8_prec", format: "%.1s", args: ["\"éa\""]},
    {name: "s_zero_flag", format: "%05s", args: ["\"ab\""]},
    {name: "f", format: "%f", args: ["3.14159"]},
    {name: "f_prec", format: "%.2f", args: ["3.14159"]},
    {name: "f_prec0", format: "%.0f", args: ["2.5"]},
    {name: "f_prec0b", format: "%.0f", args: ["3.5"]},
    {name: "f_width", format: "%10.3f", args: ["3.14159"]},
    {name: "f_neg", format: "%f", args: ["-0.5"]},
    {name: "f_alt", format: "%#.0f", args: ["3"]},
    {name: "f_big", format: "%f", args: ["1e20"]},
    {name: "F", format: "%F", args: ["1.5"]},
    {name: "f_inf", format: "%f", args: ["log(0)"]},
    {name: "f_ninf", format: "%f", args: ["-log(0)"]},
    {name: "f_nan", format: "%f", args: ["log(-1)"]},
    {name: "e", format: "%e", args: ["12345.678"]},
    {name: "E", format: "%E", args: ["12345.678"]},
    {name: "e_prec", format: "%.2e", args: ["0.000123"]},
    {name: "e_zero", format: "%e", args: ["0"]},
    {name: "e_neg_exp", format: "%e", args: ["1e-100"]},
    {name: "e_big_exp", format: "%e", args: ["1e300"]},
    {name: "g", format: "%g", args: ["100000"]},
    {name: "g_1e6", format: "%g", args: ["1000000"]},
    {name: "g_small", format: "%g", args: ["0.0001"]},
    {name: "g_smaller", format: "%g", args: ["0.00001"]},
    {name: "G", format: "%G", args: ["0.000001234"]},
    {name: "g_prec", format: "%.3g", args: ["1234.5678"]},
    {name: "g_alt", format: "%#g", args: ["1"]},
    {name: "g_prec0", format: "%.0g", args: ["12"]},
    {name: "g_trailing", format: "%g", args: ["1.50000"]},
    {name: "g_third", format: "%g", args: ["1/3"]},
    {name: "plus", format: "%+d", args: ["5"]},
    {name: "plus_neg", format: "%+d", args: ["-5"]},
    {name: "space", format: "% d", args: ["5"]},
    {name: "space_neg", format: "% d", args: ["-5"]},
    {name: "plus_space", format: "%+ d", args: ["5"]},
    {name: "zero_pad", format: "%05d", args: ["42"]},
    {name: "zero_pad_neg", format: "%05d", args: ["-42"]},
    {name: "left", format: "%-5d|", args: ["42"]},
    {name: "left_zero", format: "%-05d|", args: ["42"]},
    {name: "zero_prec", format: "%05.3d", args: ["7"]},
    {name: "prec_d", format: "%.3d", args: ["7"]},
    {name: "prec_d0", format: "%.0d", args: ["0"]},
    {name: "width_star", format: "%*d", args: ["6", "42"]},
    {name: "width_star_neg", format: "%*d|", args: ["-6", "42"]},
    {name: "prec_star", format: "%.*f", args: ["2", "3.14159"]},
    {name: "both_star", format: "%*.*f", args: ["8", "2", "3.14159"]},
    {name: "plus_f", format: "%+.1f", args: ["2.25"]},
    {name: "space_f", format: "% .1f", args: ["2.25"]},
    {name: "zero_f", format: "%08.3f", args: ["-3.14159"]},
    {name: "zero_e", format: "%012.3e", args: ["31415.9"]},
    {name: "zero_s_alt", format: "%#5s", args: ["\"a\""]},
    {name: "percent", format: "%%", args: []},
    {name: "percent_width", format: "%5%", args: []},
    {name: "percent_in_text", format: "100%% sure", args: []},
    {name: "l_modifier", format: "%ld", args: ["5"]},
    {name: "ll_modifier", format: "%lld", args: ["5"]},
    {name: "h_modifier", format: "%hd", args: ["5"]},
    {name: "lf_modifier", format: "%lf", args: ["1.5"]},
    {name: "lu_modifier", format: "%lu", args: ["5"]},
    {name: "Lf_modifier", format: "%Lf", args: ["1.5"]},
    {name: "z_modifier", format: "%zd", args: ["5"]},
    {name: "j_modifier", format: "%jd", args: ["5"]},
    {name: "hex_arg_str", format: "%d", args: ["\"0x1A\""]},
    {name: "exp_str", format: "%d", args: ["\"1e3\""]},
    {name: "empty_str_d", format: "%d", args: ["\"\""]},
    {name: "uninit_s_d", format: "[%s][%d]", args: ["u", "u"]},
    {name: "positional", format: "%2$s %1$s", args: ["\"a\"", "\"b\""]},
    {name: "quote_flag", format: "%'d", args: ["1234567"]},
    {name: "multiple", format: "%s-%s-%s", args: ["\"a\"", "\"b\"", "\"c\""]},
    {name: "extra_args", format: "%s", args: ["\"a\"", "\"b\""]},
    {name: "missing_arg", format: "%s %s", args: ["\"a\""]},
    {name: "missing_all", format: "%d", args: []},
    {name: "unknown_conv", format: "%z", args: ["\"a\""]},
    {name: "unknown_conv_y", format: "%y", args: ["5"]},
    {name: "trailing_percent", format: "abc%", args: []},
    {name: "trailing_flags", format: "abc%5", args: []},
    {name: "only_percent_arg", format: "%", args: ["1"]},
    {name: "escapes", format: r"""a\tb\\c\/d\"e\101\x41\e""", args: []},
    {name: "bad_escape", format: r"\q", args: []},
    {name: "octal_short", format: r"\1x\18", args: []},
    {name: "a_b_f_v", format: r"\a\b\f\v|", args: []},
    {name: "c_in_middle", format: "[%c]", args: ["10"]},
    {name: "s_dollar0", format: "%s", args: ["$0"]},
  ]
  out += family("printf", [c(name, printf_program(format, args)) for {name, format, args} in conversions])
  out += family(
    "printf_nonl",
    [
      c("paren_form", r"""BEGIN { printf("%d-%d\n", 1, 2) }"""),
      c("paren_form_redirect", r"""BEGIN { printf("%s\n", "x") > "/dev/stdout" }"""),
      c("print_paren_list", "BEGIN { print(\"a\", \"b\") }"),
      c("print_paren_list_redirect", "BEGIN { print(\"a\", \"b\") > \"/dev/stdout\" }"),
      c("print_paren_expr_concat", "BEGIN { print (1)(2) }"),
      c("print_paren_then_more", "BEGIN { print (1)+2, 3 }"),
      c("print_gt_in_paren", "BEGIN { print (1 > 2) }"),
      c("print_gt_unparen_redirects", "BEGIN { print 1 > 2; getline x < \"2\"; print x }"),
      c("printf_no_args", "BEGIN { printf }"),
      c("print_empty_print_dollar0", "{ print }", "a b\n"),
      c("printf_reuse_format_not", r"""BEGIN { printf "%s %s\n", "a", "b", "c" }"""),
      c("printf_format_number", "BEGIN { printf 42; print \"\" }"),
      c("printf_format_from_var", r"""BEGIN { f = "%05.1f|\n"; printf f, 2.345 }"""),
      c("printf_uninit_format", "BEGIN { printf x; print \"ok\" }"),
      c("sprintf_basic", "BEGIN { x = sprintf(\"%3d|%-3d|%03d\", 5, 5, 5); print x }"),
      c("sprintf_no_args", "BEGIN { print sprintf(\"plain\") }"),
      c("sprintf_one_arg_percent", "BEGIN { print sprintf(\"%d%%\", 50) }"),
      c("sprintf_too_few", "BEGIN { print sprintf() }"),
      c("sprintf_int_arg_format", "BEGIN { print sprintf(5) }"),
      c("sprintf_long", "BEGIN { s = sprintf(\"%1000d\", 1); print length(s) }"),
      c("sprintf_nested", "BEGIN { print sprintf(\"%s\", sprintf(\"%d\", 3.7)) }"),
      c("printf_c_loop", "BEGIN { for (i = 72; i < 76; i++) printf \"%c\", i; print \"\" }"),
      c("printf_numeric_string_s", r"""{ printf "%s|%d|%.1f\n", $1, $1, $1 }""", "3.10\n0x10\n1e2\n"),
      c(
        "printf_very_long_s",
        "BEGIN { s = sprintf(\"%s\", \"x\"); for (i = 0; i < 12; i++) s = s s; print length(sprintf(\"%s%s\", s, s)) }",
      ),
      c("ofmt_in_print_not_printf", r"""BEGIN { OFMT = "%.2f"; x = 3.14159; print x; printf "%s\n", x; print x "" }"""),
      c("ofmt_integer_unaffected", "BEGIN { OFMT = \"%.2f\"; print 3, 3.0, 1e3 }"),
      c("convfmt_concat", "BEGIN { CONVFMT = \"%.2f\"; x = 3.14159; y = x \"\"; print y; a[x] = 1; for (k in a) print k }"),
      c("convfmt_integer", "BEGIN { CONVFMT = \"%.2f\"; x = 17; print (x \"\") }"),
      c("convfmt_array_subscript_int_valued", "BEGIN { a[1.0] = \"x\"; print a[1], (1 in a), (\"1\" in a) }"),
    ],
  )
  out
}

# String functions
pure string_functions() -> List[Case] {
  var out: List[Case] = []
  out += family(
    "str",
    [
      c(
        "length_forms",
        "{ print length, length(), length($0), length($1), length(\"héllo\"), length(12345), length(1/3) }",
        "abc def\n",
      ),
      c("length_uninit", "BEGIN { print length(x), length() }"),
      c("length_array", "BEGIN { a[1]; a[2]; a[\"x\"]; print length(a) }"),
      c("length_after_delete", "BEGIN { a[1]; a[2]; delete a[1]; print length(a); delete a; print length(a) }"),
      c(
        "substr_basic",
        "BEGIN { s = \"hello\"; print substr(s, 2), substr(s, 2, 3), substr(s, 0), substr(s, -1, 3), substr(s, 4, 100), substr(s, 6), substr(s, 5, 1) }",
      ),
      c(
        "substr_fractions",
        "BEGIN { s = \"hello\"; print substr(s, 1.5, 2), substr(s, 1.5), substr(s, 0.5, 1), substr(s, 2, 1.5), substr(s, 2, 0.4) }",
      ),
      c("substr_zero_len", "BEGIN { print \"[\" substr(\"hello\", 2, 0) \"]\", \"[\" substr(\"hello\", 2, -1) \"]\" }"),
      c("substr_nan", "BEGIN { print \"[\" substr(\"hello\", \"x\") \"]\", \"[\" substr(\"hello\", 2, \"x\") \"]\" }"),
      c("substr_utf8", "BEGIN { print substr(\"héllo wörld\", 2, 4) }"),
      c("substr_number_arg", "BEGIN { print substr(12345, 2, 3) }"),
      c("substr_big", "BEGIN { print substr(\"hello\", 2, 1e10), substr(\"hello\", -1e10, 1e10+3) }"),
      c(
        "index_basic",
        "BEGIN { print index(\"abcabc\", \"ca\"), index(\"abc\", \"\"), index(\"\", \"a\"), index(\"abc\", \"abcd\"), index(\"héllo\", \"l\"), index(\"a.c\", \".\") }",
      ),
      c("index_regex_literal_not_allowed_runtime", "BEGIN { print index(\"a1b\", 1) }"),
      c("split_basic", "BEGIN { n = split(\"a b  c\", arr); print n, arr[1], arr[3] }"),
      c("split_char", "BEGIN { n = split(\"a:b:c\", arr, \":\"); print n, arr[1], arr[3] }"),
      c("split_regex", "BEGIN { n = split(\"a1b22c\", arr, /[0-9]+/); print n, arr[1], arr[2], arr[3] }"),
      c("split_string_regex", "BEGIN { n = split(\"a1b22c\", arr, \"[0-9]+\"); print n, arr[3] }"),
      c("split_empty_string", "BEGIN { n = split(\"\", arr); print n, length(arr) }"),
      c("split_empty_sep", "BEGIN { n = split(\"abc\", arr, \"\"); print n, arr[1], arr[2], arr[3] }"),
      c("split_space_string_sep", "BEGIN { n = split(\"  a  b \", arr, \" \"); print n, arr[1], arr[2] }"),
      c("split_clears_array", "BEGIN { arr[9] = 1; n = split(\"a b\", arr); print n, (9 in arr) }"),
      c("split_single_regex_char_literal", "BEGIN { n = split(\"a.b.c\", arr, \".\"); print n }"),
      c("split_pipe_char", "BEGIN { n = split(\"a|b|c\", arr, \"|\"); print n }"),
      c("split_seps_gawk", "BEGIN { n = split(\"a1b22c\", arr, /[0-9]+/, seps); print n, seps[1], seps[2] }"),
      c("split_numeric_strings", "BEGIN { split(\"10 9\", a); print (a[1] < a[2]), (a[1] > a[2]) }"),
      c("split_leading_sep", "BEGIN { n = split(\",a,b\", arr, \",\"); print n, \"[\" arr[1] \"]\" }"),
      c("split_trailing_sep", "BEGIN { n = split(\"a,b,\", arr, \",\"); print n, \"[\" arr[3] \"]\" }"),
      c("split_tab_sep", r"""BEGIN { n = split("a\tb c", arr, "\t"); print n, arr[2] }"""),
      c("split_regex_anchor", "BEGIN { n = split(\"abab\", arr, /^a/); print n, \"[\" arr[1] \"]\" }"),
      c("split_fs_assigned", "BEGIN { FS = \",\"; n = split(\"a,b c\", arr); print n }"),
      c("split_scalar_target", "BEGIN { x = 1; split(\"a b\", x) }"),
      c("sub_basic", "{ n = sub(/o/, \"0\"); print n, $0 }", "foo boo\n"),
      c("sub_no_match", "{ n = sub(/z/, \"0\"); print n, $0 }", "foo boo\n"),
      c("sub_field", "{ sub(/o+/, \"0\", $1); print; print NF }", "foo boo\n"),
      c("sub_field_whole_rebuild", "BEGIN { OFS = \"-\" } { sub(/o/, \"0\", $2); print }", "foo boo bar\n"),
      c("sub_dollar0_resplits", "{ sub(/ /, \"  \"); print NF }", "a b\n"),
      c("sub_var", "BEGIN { s = \"hello\"; sub(/l+/, \"[&]\", s); print s }"),
      c("sub_array_elem", "BEGIN { a[\"k\"] = \"hello\"; sub(/l/, \"L\", a[\"k\"]); print a[\"k\"] }"),
      c("sub_ampersand", "BEGIN { s = \"abc\"; gsub(/b/, \"[&&]\", s); print s }"),
      c("sub_escaped_ampersand", r"""BEGIN { s = "abc"; gsub(/b/, "\\&", s); print s }"""),
      c("sub_backslash_amp", r"""BEGIN { s = "abc"; gsub(/b/, "\\\\&", s); print s }"""),
      c("sub_backslash_literal", r"""BEGIN { s = "abc"; gsub(/b/, "\\n", s); print s }"""),
      c("sub_double_backslash_lit", r"""BEGIN { s = "abc"; sub(/b/, "x\\\\y", s); print s }"""),
      c("gsub_all", "BEGIN { s = \"banana\"; n = gsub(/a/, \"A\", s); print n, s }"),
      c("gsub_empty_match", "BEGIN { s = \"abc\"; n = gsub(/x*/, \"-\", s); print n, s }"),
      c("gsub_empty_match_after", "BEGIN { s = \"abc\"; n = gsub(/b*/, \"-\", s); print n, s }"),
      c("gsub_anchor_start", "BEGIN { s = \"aaa\"; n = gsub(/^a/, \"b\", s); print n, s }"),
      c("gsub_anchor_end", "BEGIN { s = \"aaa\"; n = gsub(/a$/, \"b\", s); print n, s }"),
      c("gsub_empty_string_input", "BEGIN { s = \"\"; n = gsub(/^/, \"x\", s); print n, s }"),
      c("gsub_dot", "BEGIN { s = \"a.b\"; gsub(\".\", \"x\", s); print s }"),
      c("gsub_string_regex_escaped_dot", r"""BEGIN { s = "a.b"; gsub("\\.", "x", s); print s }"""),
      c("gsub_string_regex_single_escape", r"""BEGIN { s = "a.b"; gsub("\.", "x", s); print s }"""),
      c("gsub_regex_literal_slash", r"""BEGIN { s = "a/b"; gsub(/\//, "-", s); print s }"""),
      c("gsub_in_dollar0", "{ gsub(/[aeiou]/, \"#\"); print; print NF }", "hello world\n"),
      c("gsub_fields_nf_change", "{ gsub(/ /, \"\"); print NF }", "a b c\n"),
      c("gsub_replace_with_number", "BEGIN { s = \"a1\"; gsub(/1/, 2.5, s); print s }"),
      c("gsub_target_number", "BEGIN { x = 1121; gsub(/1/, \"x\", x); print x }"),
      c("gsub_returns_zero_noassign", "BEGIN { s = \"abc\"; print gsub(/z/, \"y\", s), s }"),
      c("gsub_utf8", "BEGIN { s = \"héllo\"; gsub(/é/, \"e\", s); print s; gsub(/./, \"x\", s); print s }"),
      c("gsub_overlapping", "BEGIN { s = \"aaaa\"; print gsub(/aa/, \"b\", s), s }"),
      c("gsub_longest", "BEGIN { s = \"abcabc\"; print gsub(/a|ab|abc/, \"X\", s), s }"),
      c("gsub_bracket", "BEGIN { s = \"a-b_c\"; gsub(/[-_]/, \" \", s); print s }"),
      c("gsub_class", "BEGIN { s = \"a1 b2\"; gsub(/[[:digit:]]/, \"#\", s); print s }"),
      c("gsub_interval", "BEGIN { s = \"aaaa\"; gsub(/a{2}/, \"X\", s); print s }"),
      c("gsub_target_literal_error", "BEGIN { gsub(/a/, \"b\", \"abc\") }"),
      c("gsub_target_expr_error", "BEGIN { s = \"a\"; gsub(/a/, \"b\", s \"x\") }"),
      c("sub_regex_from_var", "BEGIN { r = \"o+\"; s = \"foo\"; sub(r, \"0\", s); print s }"),
      c("sub_dynamic_escape_plus", r"""BEGIN { s = "a+b"; sub("\\+", "-", s); print s }"""),
      c("gsub_case", "BEGIN { s = \"Aa\"; gsub(/a/, \"x\", s); print s }"),
      c("match_basic", "BEGIN { print match(\"foobar\", /o+/), RSTART, RLENGTH }"),
      c("match_nomatch", "BEGIN { print match(\"foobar\", /z/), RSTART, RLENGTH }"),
      c("match_empty", "BEGIN { print match(\"foobar\", /x*/), RSTART, RLENGTH }"),
      c("match_anchor", "BEGIN { print match(\"foobar\", /bar$/), RSTART, RLENGTH }"),
      c("match_utf8", "BEGIN { print match(\"héllo\", /l+/), RSTART, RLENGTH }"),
      c("match_string_regex", r"""BEGIN { print match("a.b", "\\."), RSTART }"""),
      c(
        "match_array_gawk",
        "BEGIN { print match(\"foobar\", /(o+)(b)/, m), m[0], m[1], m[2], m[1, \"start\"], m[1, \"length\"] }",
      ),
      c("match_longest_leftmost", "BEGIN { match(\"xabcabcy\", /(abc)+|ab/); print RSTART, RLENGTH }"),
      c("match_numbers", "BEGIN { print match(12345, 34), RSTART, RLENGTH }"),
      c("tolower_toupper", "BEGIN { print tolower(\"ABC Def 123\"), toupper(\"abc Def 123\") }"),
      c("tolower_utf8", "BEGIN { print tolower(\"ÀÉÎ\"), toupper(\"àéî ß\") }"),
      c("tolower_number", "BEGIN { print toupper(1e3), tolower(0.5) }"),
      c("concat_numbers", "BEGIN { print 1 2, 1+2 3, 1 \" \" 2, -1 -2 }"),
      c("concat_compare_precedence", "BEGIN { print (1 2 < 13), (\"a\" \"b\" == \"ab\") }"),
      c(
        "string_comparison",
        "BEGIN { print (\"a\" < \"b\"), (\"abc\" < \"abd\"), (\"a\" < \"B\"), (\"\" < \"a\"), (\"10\" < \"9\"), (10 < 9), (\"é\" > \"z\") }",
      ),
      c("string_number_compare", "BEGIN { print (10 < \"9\"), (\"10\" == 10), (1e1 == \"10\"), (x == 0), (x == \"\") }"),
      c("field_vs_string_const", "{ print ($1 == \"10\"), ($1 == 10), ($1 < \"9\") }", "10\n10.0\n"),
      c("getline_var_strnum", "BEGIN { \"echo 10\" | getline v; print (v < 9), (v == 10.0) }"),
      c("substr_assign_back", "{ $0 = substr($0, 3); print $1 }", "abc def\n"),
      c("long_string", "BEGIN { s = \"x\"; for (i = 0; i < 16; i++) s = s s; print length(s) }"),
      c("repeat_loop_concat", "BEGIN { for (i = 0; i < 5; i++) s = s i; print s }"),
    ],
  )
  out
}

# Numbers, arithmetic and conversion
pure numbers() -> List[Case] {
  var out: List[Case] = []
  out += family(
    "num",
    [
      c("integer_output", "BEGIN { print 1e6, 1e16, 1e17, 1e18, 2^53, 2^53 + 1, 2^63, 2^64, 1e30, 123456789012345678 }"),
      c("negative_zero", "BEGIN { print -0, 0 * -1, -0 \"\" , 1 / -1e400 }"),
      c("float_output", "BEGIN { print 0.1 + 0.2, 1/3, 100/3, 1e-5, 123456.789, 1234567.89, 0.000001234, 3.0, 3.10 }"),
      c("inf_nan_output", "BEGIN { x = 2^1024; print x, -x; y = x - x; print y }"),
      c("log_negative", "BEGIN { print log(-1) }"),
      c("log_zero", "BEGIN { print log(0) }"),
      c("sqrt_negative", "BEGIN { print sqrt(-1) }"),
      c("exp_overflow", "BEGIN { print exp(1000), exp(-1000) }"),
      c("exp_basic", r"""BEGIN { printf "%.6f %.6f\n", exp(1), exp(0) }"""),
      c("trig", r"""BEGIN { printf "%.6f %.6f %.6f %.6f\n", sin(1), cos(1), atan2(1, 1), atan2(-1, -1) }"""),
      c("int_func", "BEGIN { print int(3.9), int(-3.9), int(\"4.7abc\"), int(\"\"), int(\"abc\"), int(1e30), int(-0.5) }"),
      c("sqrt_func", "BEGIN { print sqrt(16), sqrt(2), sqrt(0) }"),
      c("division", "BEGIN { print 7 / 2, -7 / 2, 6 / 3, 1 / 4 }"),
      c("modulo", "BEGIN { print 7 % 3, -7 % 3, 7 % -3, 7.5 % 2, -7.5 % 2, 5 % 0.3 }"),
      c("power", "BEGIN { print 2^10, 2**10, 2^0.5, 2^-1, (-8)^(1/3), 0^0, 2^3^2, -2^2 }"),
      c("power_assign", "BEGIN { x = 2; x ^= 3; print x; x **= 2; print x }"),
      c("div_zero_runtime", "BEGIN { x = 0; print 1 / x }"),
      c("mod_zero_runtime", "BEGIN { x = 0; print 1 % x }"),
      c("div_zero_assign", "BEGIN { x = 0; y = 5; y /= x }"),
      c("mod_zero_assign", "BEGIN { x = 0; y = 5; y %= x }"),
      c("unary_ops", "BEGIN { x = 5; print -x, +x, !x, !0, !\"\", !\"a\", - -x, !!x, -\"3x\" }"),
      c("increment_ops", "BEGIN { x = 5; print x++, x, ++x, x--, x, --x }"),
      c("increment_uninit", "BEGIN { print x++, x; print ++y; print z--, z }"),
      c("pre_post_arrays", "BEGIN { a[1]++; ++a[1]; print a[1]--; print a[1] }"),
      c("compound_assign", "BEGIN { x = 10; x += 5; x -= 3; x *= 2; x /= 4; x %= 4; print x }"),
      c("assign_chain", "BEGIN { a = b = c = 7; print a, b, c }"),
      c("assign_value", "BEGIN { print (x = 5) + 1, x }"),
      c("precedence_mixed", "BEGIN { print 1 + 2 * 3 - 4 / 2 % 3, 2 * 3 ^ 2, -3 ^ 2, !1 + 1, 1 - -1, 1 - - 1 }"),
      c(
        "logical_ops",
        "BEGIN { print (1 && 0), (1 || 0), (0 || 0), (\"a\" && \"b\"), (\"\" || 0), (1 && \"0\"), (\"0\" && 1) }",
      ),
      c("comparison_chain", "BEGIN { print (1 < 2) < 3, 1 < 2 < 3, (3 > 2) > 1 }"),
      c("ternary", "BEGIN { print 1 ? \"y\" : \"n\", 0 ? \"y\" : \"n\", 1 ? 2 ? \"a\" : \"b\" : \"c\", 0 ? 1 : 0 ? 2 : 3 }"),
      c("ternary_assign", "BEGIN { x = 1 ? 2 : 3; y = 0 ? 2 : 3; print x, y }"),
      c("in_precedence", "BEGIN { a[1]; print (1 in a), !(2 in a), 1 in a == 1 }"),
      c("match_precedence", "BEGIN { print \"ab\" ~ \"a\" \"b\", (\"ab\" ~ \"a\") \"b\" }"),
      c(
        "string_to_number",
        "BEGIN { print \"3x\"+0, \"x3\"+0, \" 3 \"+0, \"3e2\"+0, \".5\"+0, \"+5\"+0, \"-5\"+0, \"0x1f\"+0, \"1e\"+0, \"1e+\"+0, \"0b11\"+0, \"1_000\"+0 }",
      ),
      c(
        "string_to_number_special",
        "BEGIN { print \"inf\"+0, \"nan\"+0, \"+inf\"+0, \"-nan\"+0, \"infinity\"+0, \"+nan\"+0, \"-inf\"+0 }",
      ),
      c(
        "number_to_string",
        "BEGIN { print (0.1 \"\") , (1e6 \"\"), (1e-6 \"\"), (123456789 \"\"), (1234567.5 \"\"), (0.30000000000000004 \"\") }",
      ),
      c("convfmt_effect", "BEGIN { CONVFMT = \"%d\"; x = 3.9; print (x \"\"), (x + 0 \"\") }"),
      c("convfmt_int_values", "BEGIN { CONVFMT = \"%.1f\"; x = 12; y = x \"\"; print y; z = 12.34; print z \"\" }"),
      c("ofmt_effect", "BEGIN { OFMT = \"%.1f\"; print 3.14159, 3.14159 \"\", 7 }"),
      c("numeric_string_input", "{ print ($1 == 1), ($1 == \"1\"), ($1 + 0 == 1) }", "1.0\n01\n+1\n1e0\n 1 \n"),
      c("hex_input_decimal", "{ print $1 + 0 }", "0x10\n0X1f\n010\n"),
      c("octal_program_literal", "BEGIN { print 010, 0x10, 011 + 0, 1e2, 1E2, .5, 5., 0.5e1 }"),
      c("large_literals", "BEGIN { print 99999999999999999999, 0.000000000000000000001, 1e308 * 10 }"),
      c("rand_range", "BEGIN { r = rand(); print (r >= 0 && r < 1) }"),
      c("srand_return", "BEGIN { print srand(5), srand(7), srand() }"),
      c("srand_default_returns_zero_first", "BEGIN { print srand() }"),
      c("rand_deterministic_seed", "BEGIN { srand(1); a = rand(); srand(1); b = rand(); print (a == b) }"),
      c("rand_first_value", "BEGIN { print rand() }"),
      c("rand_sequence_seeded", "BEGIN { srand(42); print rand(), rand(), rand() }"),
      c("rand_int_scaled", "BEGIN { srand(7); for (i = 0; i < 5; i++) printf \"%d \", int(rand() * 100); print \"\" }"),
      c("bitops", "BEGIN { print and(12, 10), or(12, 10), xor(12, 10), lshift(1, 8), rshift(256, 4), compl(0) }"),
      c("bitops_neg", "BEGIN { print and(-1, 1) }"),
      c("bitops_float", "BEGIN { print and(12.9, 10.1) }"),
      c("bitops_multi", "BEGIN { print and(15, 7, 3), or(1, 2, 4) }"),
      c("strtonum_hex", "BEGIN { print strtonum(\"0x1F\"), strtonum(\"017\"), strtonum(\"12abc\"), strtonum(\"abc\") }"),
      c(
        "int_conversion_string_array_index",
        "BEGIN { a[01] = 1; a[\"01\"] = 2; for (k in a) n++; print n, a[1], a[\"01\"] }",
      ),
      c("float_index_conversion", "BEGIN { a[0.1 + 0.2] = 1; for (k in a) print k }"),
      c("number_index_integer_float", "BEGIN { a[3.0] = 1; a[3] = 2; print length(a) }"),
      c("negative_index", "BEGIN { a[-1] = 5; print a[-1], (-1 in a), (\"-1\" in a) }"),
      c("large_loop", "BEGIN { for (i = 0; i < 20000; i++) s += i; print s }"),
      c("fp_loop", "BEGIN { for (x = 0; x < 1; x += 0.1) n++; print n }"),
      c("timestamp_funcs_exist", "BEGIN { print typeof(systime()) }"),
      c("strftime_fixed", "BEGIN { print strftime(\"%Y-%m-%d %H:%M:%S\", 0, 1) }"),
      c("mktime_fixed", "BEGIN { print mktime(\"2020 01 01 00 00 00\") > 0 }"),
      c("gensub_basic", r"""BEGIN { print gensub(/(a)(b)/, "\\2\\1", "g", "abab") }"""),
      c("asort_basic", "BEGIN { a[1] = \"c\"; a[2] = \"a\"; a[3] = \"b\"; n = asort(a); print n, a[1], a[2], a[3] }"),
      c("asorti_basic", "BEGIN { a[\"z\"]; a[\"x\"]; a[\"y\"]; n = asorti(a, b); print n, b[1], b[2], b[3] }"),
      c("patsplit_basic", "BEGIN { n = patsplit(\"a1b2\", arr, /[0-9]/); print n, arr[1] }"),
      c("fflush_exists", "BEGIN { print fflush(), fflush(\"\") }"),
      c("typeof_basic", "BEGIN { x = 1; print typeof(x), typeof(y), typeof(\"a\") }"),
      c("isarray_basic", "BEGIN { a[1]; print isarray(a), isarray(x) }"),
    ],
  )
  out
}

# Arrays, subscripts and for-in
pure arrays() -> List[Case] {
  var out: List[Case] = []
  out += family(
    "arr",
    [
      c("basic", "BEGIN { a[\"x\"] = 1; a[\"y\"] = 2; print a[\"x\"] + a[\"y\"], length(a) }"),
      c("reference_creates", "BEGIN { if (a[\"k\"] == \"\") print \"empty\"; print (\"k\" in a), length(a) }"),
      c("in_does_not_create", "BEGIN { print (\"k\" in a), length(a) }"),
      c("delete_elem", "BEGIN { a[1]; a[2]; delete a[1]; print (1 in a), (2 in a) }"),
      c("delete_whole", "BEGIN { a[1]; a[2]; delete a; print length(a) }"),
      c("delete_missing", "BEGIN { delete a[\"x\"]; print length(a) }"),
      c("delete_in_loop", "BEGIN { for (i = 0; i < 5; i++) a[i]; for (k in a) delete a[k]; print length(a) }"),
      c(
        "multi_dim",
        "BEGIN { a[1, 2] = \"x\"; for (k in a) { n = split(k, p, SUBSEP); print n, p[1], p[2] }; print ((1, 2) in a), ((2, 1) in a) }",
      ),
      c("subsep_custom", "BEGIN { SUBSEP = \":\"; a[1, 2] = 3; for (k in a) print k }"),
      c("subsep_default_char", "BEGIN { a[\"a\", \"b\"] = 1; for (k in a) print length(k) }"),
      c("number_vs_string_key", "BEGIN { a[1] = \"n\"; a[\"1\"] = \"s\"; print length(a), a[1] }"),
      c("float_key", "BEGIN { a[0.5] = 1; a[\"0.5\"] = 2; print length(a) }"),
      c("key_from_field", "{ c[$1]++ } END { for (k in c) print k, c[k] | \"sort\" }", "a\nb\na\nc\na\n"),
      c(
        "count_words",
        "{ for (i = 1; i <= NF; i++) w[$i]++ } END { n = 0; for (k in w) n += w[k]; print n, length(w) }",
        text,
      ),
      c(
        "for_in_sorted_via_pipe",
        "BEGIN { a[\"b\"]; a[\"a\"]; a[\"c\"]; for (k in a) print k | \"sort\"; close(\"sort\"); print \"done\" }",
      ),
      c("for_in_numeric_small", "BEGIN { for (i = 1; i <= 5; i++) a[i] = i; for (k in a) printf \"%s \", k; print \"\" }"),
      c(
        "for_in_string_keys",
        "BEGIN { a[\"one\"]; a[\"two\"]; a[\"three\"]; a[\"four\"]; for (k in a) printf \"%s \", k; print \"\" }",
      ),
      c("for_in_ten", "BEGIN { for (i = 1; i <= 10; i++) a[i]; for (k in a) printf \"%s \", k; print \"\" }"),
      c("for_in_zero_based", "BEGIN { for (i = 0; i < 8; i++) a[i]; for (k in a) printf \"%s \", k; print \"\" }"),
      c("for_in_single", "BEGIN { a[\"only\"]; for (k in a) print k }"),
      c("for_in_break", "BEGIN { a[1]; a[2]; a[3]; for (k in a) { n++; break }; print n }"),
      c("for_in_modify_during", "BEGIN { a[1]; a[2]; for (k in a) { a[k + 10] = 1; n++ }; print n >= 2 }"),
      c("for_in_loop_var_persists", "BEGIN { a[\"x\"]; for (k in a); print k }"),
      c("array_as_scalar_error", "BEGIN { a[1] = 1; print a }"),
      c("scalar_as_array_error", "BEGIN { x = 1; x[1] = 2 }"),
      c("scalar_in_array_op_error", "BEGIN { x = 1; print (1 in x) }"),
      c("uninit_as_array_then_scalar_error", "BEGIN { a[1]; a = 5 }"),
      c("delete_scalar_error", "BEGIN { x = 1; delete x }"),
      c("array_assign_whole_error", "BEGIN { a[1]; b = a }"),
      c(
        "param_array_passed",
        "function fill(arr, n,   i) { for (i = 1; i <= n; i++) arr[i] = i * i } BEGIN { fill(sq, 4); print sq[1], sq[4], length(sq) }",
      ),
      c("param_array_untyped_callee_creates", "function f(a) { a[\"k\"] = 1 } BEGIN { f(x); print length(x), x[\"k\"] }"),
      c(
        "array_function_return_values",
        "function total(a,   s, k) { for (k in a) s += a[k]; return s } BEGIN { v[1] = 10; v[2] = 20; print total(v) }",
      ),
      c("array_in_condition", "BEGIN { a[\"x\"]; if (\"x\" in a) print \"yes\"; if (!(\"y\" in a)) print \"no\" }"),
      c("array_uninit_elem_type", "BEGIN { if (a[1] == 0 && a[1] == \"\") print \"both\" }"),
      c("array_elem_numeric_string", "{ a[NR] = $1 } END { print (a[1] < a[2]), (a[1] == 10) }", "10\n9\n"),
      c("array_assign_op", "BEGIN { a[\"x\"] += 5; a[\"x\"] *= 2; print a[\"x\"] }"),
      c("array_incr_in_subscript", "BEGIN { i = 0; a[i++] = \"a\"; a[i++] = \"b\"; print i, a[0], a[1] }"),
      c("array_subscript_expr", "BEGIN { a[1 + 1] = \"two\"; a[\"x\" \"y\"] = \"xy\"; print a[2], a[\"xy\"] }"),
      c("nested_subscript", "BEGIN { a[1] = 2; b[2] = 3; print b[a[1]] }"),
      c("huge_array", "BEGIN { for (i = 0; i < 3000; i++) a[i] = i; print length(a), a[2999] }"),
      c("subscript_empty_string", "BEGIN { a[\"\"] = 1; print length(a), a[\"\"] }"),
      c("subscript_uninit", "BEGIN { a[u] = 1; print length(a), (\"\" in a) }"),
      c("subscript_ofmt_not_used", "BEGIN { OFMT = \"%.1f\"; a[3.14159] = 1; for (k in a) print k }"),
      c("subscript_convfmt_used", "BEGIN { CONVFMT = \"%.2f\"; a[3.14159] = 1; for (k in a) print k }"),
      c("delete_then_length_loop", "BEGIN { a[1]; a[2]; a[3]; delete a[2]; for (k in a) n++; print n }"),
      c("array_split_then_delete_all", "BEGIN { n = split(\"a b c\", p); delete p; print length(p) }"),
      c(
        "environ_exists",
        "BEGIN { print (\"HOME\" in ENVIRON), ENVIRON[\"AWKTEST\"] }",
        environment: [
          {
            name: "AWKTEST",
            value: "v1",
          },
        ],
      ),
      c(
        "environ_numeric_string",
        "BEGIN { print (ENVIRON[\"N\"] == 10), (ENVIRON[\"N\"] < 9) }",
        environment: [
          {
            name: "N",
            value: "10",
          },
        ],
      ),
      c(
        "environ_loop_count",
        "BEGIN { for (k in ENVIRON) if (k == \"AWKTEST\") print \"found\" }",
        environment: [
          {
            name: "AWKTEST",
            value: "v1",
          },
        ],
      ),
    ],
  )
  out
}

# User-defined functions and scoping
pure user_functions() -> List[Case] {
  var out: List[Case] = []
  out += family(
    "fn",
    [
      c("basic", "function add(a, b) { return a + b } BEGIN { print add(2, 3) }"),
      c("recursion", "function fact(n) { return n <= 1 ? 1 : n * fact(n - 1) } BEGIN { print fact(10), fact(20) }"),
      c("fib", "function fib(n) { return n < 2 ? n : fib(n - 1) + fib(n - 2) } BEGIN { print fib(15) }"),
      c("locals", "function f(a,   t) { t = a * 2; return t } BEGIN { t = 5; print f(3), t }"),
      c("local_array", "function f(  loc) { loc[1] = 1; return length(loc) } BEGIN { print f(), f() }"),
      c("missing_args_uninit", "function f(a, b) { return \"[\" a \"][\" b \"]\" } BEGIN { print f(1) }"),
      c("too_many_args_error", "function f(a) { return a } BEGIN { print f(1, 2) }"),
      c("return_no_value", "function f() { return } BEGIN { x = f(); print \"[\" x \"]\" }"),
      c("no_return", "function f() { } BEGIN { x = f(); print \"[\" x \"]\", length(x) }"),
      c("globals_visible", "function f() { g = 5 } BEGIN { f(); print g }"),
      c("scalar_by_value", "function f(a) { a = 99 } BEGIN { x = 1; f(x); print x }"),
      c("array_by_ref", "function f(a) { a[1] = 99 } BEGIN { x[1] = 1; f(x); print x[1] }"),
      c("func_keyword", "func f() { return 7 } BEGIN { print f() }"),
      c("call_before_define", "BEGIN { print later(2) } function later(n) { return n * 3 }"),
      c("undefined_function", "BEGIN { print nosuch(1) }"),
      c("newline_before_brace", "function f(a)\n{\n return a + 1\n}\nBEGIN { print f(1) }"),
      c("name_is_variable_error", "function f() { return 1 } BEGIN { f = 2 }"),
      c("param_same_as_function_error", "function f(f) { return 1 } BEGIN { print f(1) }"),
      c("duplicate_param_error", "function f(a, a) { return 1 } BEGIN { print f(1, 2) }"),
      c("duplicate_function_error", "function f() { return 1 } function f() { return 2 } BEGIN { print f() }"),
      c("builtin_name_error", "function length() { return 1 } BEGIN { print 1 }"),
      c(
        "recursion_with_array",
        "function walk(a, n) { if (n == 0) return; a[n] = n; walk(a, n - 1) } BEGIN { walk(arr, 5); print length(arr) }",
      ),
      c("deep_recursion", "function d(n) { return n == 0 ? 0 : 1 + d(n - 1) } BEGIN { print d(150) }"),
      c("function_modifies_fields", "function up() { $0 = toupper($0) } { up(); print }", "abc\n"),
      c("function_sets_nf", "function f() { NF = 1 } { f(); print }", "a b c\n"),
      c("function_in_pattern", "function big(x) { return x > 5 } big($1)", "3\n9\n6\n"),
      c("call_with_regex_arg", "function m(s) { return s ~ /a/ } BEGIN { print m(\"abc\"), m(\"xyz\") }"),
      c("call_with_array_elem", "function f(v) { return v + 1 } BEGIN { a[1] = 4; print f(a[1]) }"),
      c(
        "function_getline_inside",
        "function rd(   l) { getline l < \"f\"; return l } BEGIN { print rd(), rd() }",
        files: [
          {
            name: "f",
            text: "one\ntwo\n",
          },
        ],
      ),
      c("space_before_paren_call_error", "function f(x) { return x } BEGIN { print f (1) }"),
      c("function_params_shadow_global_array", "function f(a) { a = 1; return a } BEGIN { a[1] = 5; print f(2) }"),
      c(
        "untyped_param_scalar_then_array_use",
        "function g(p) { p[\"k\"] = 1 } function f(q) { g(q); return length(q) } BEGIN { print f(z), length(z) }",
      ),
      c("function_return_array_elem", "function f(a) { return a[\"x\"] } BEGIN { b[\"x\"] = \"bx\"; print f(b) }"),
      c("return_outside_function", "BEGIN { return 1 }"),
      c("next_in_begin", "BEGIN { next }"),
      c("next_in_end", "END { next }", "a\n"),
      c("next_in_function_in_begin", "function f() { next } BEGIN { f() }"),
      c("getline_into_param", "function f(v) { \"echo hi\" | getline v; return v } BEGIN { print f() }"),
    ],
  )
  out
}

# Output redirection, close, system, ARGV, uninitialized, errors
pure output_and_errors() -> List[Case] {
  var out: List[Case] = []
  out += family(
    "io",
    [
      c(
        "print_to_file",
        "BEGIN { print \"hello\" > \"out\"; close(\"out\"); while ((getline l < \"out\") > 0) print \"read:\", l }",
      ),
      c(
        "print_to_file_truncates_once",
        "BEGIN { print \"a\" > \"out\"; print \"b\" > \"out\"; close(\"out\"); while ((getline l < \"out\") > 0) print l }",
      ),
      c(
        "append_file",
        "BEGIN { print \"a\" >> \"out\"; close(\"out\"); print \"b\" >> \"out\"; close(\"out\"); while ((getline l < \"out\") > 0) print l }",
        files: [
          {
            name: "out",
            text: "old\n",
          },
        ],
      ),
      c(
        "truncate_existing",
        "BEGIN { print \"new\" > \"out\"; close(\"out\"); while ((getline l < \"out\") > 0) print l }",
        files: [
          {
            name: "out",
            text: "old line\nmore\n",
          },
        ],
      ),
      c(
        "close_reopen_truncates",
        "BEGIN { print \"a\" > \"out\"; close(\"out\"); print \"b\" > \"out\"; close(\"out\"); while ((getline l < \"out\") > 0) print l }",
      ),
      c(
        "file_visible_at_exit",
        "{ print $0 > \"copy\" } END { close(\"copy\"); while ((getline l < \"copy\") > 0) n++; print n }",
        "a\nb\nc\n",
      ),
      c("redirect_expression_name", "BEGIN { f = \"o\" \"ut\"; print \"x\" > f; close(f); getline l < f; print l }"),
      c(
        "redirect_concat_unparenthesized",
        "BEGIN { print \"x\" > \"o\" \"ut\"; close(\"out\"); getline l < \"out\"; print l }",
      ),
      c("redirect_printf", r"""BEGIN { printf "%d-%s\n", 5, "x" > "out"; close("out"); getline l < "out"; print l }"""),
      c(
        "redirect_multiple_files",
        "BEGIN { print \"1\" > \"o1\"; print \"2\" > \"o2\"; close(\"o1\"); close(\"o2\"); getline a < \"o1\"; getline b < \"o2\"; print a, b }",
      ),
      c(
        "redirect_files_by_field",
        "{ print $2 > $1 \".txt\" } END { close(\"a.txt\"); close(\"b.txt\"); while ((getline l < \"a.txt\") > 0) print \"a:\", l; while ((getline l < \"b.txt\") > 0) print \"b:\", l }",
        "a 1\nb 2\na 3\n",
      ),
      c("redirect_unwritable", "BEGIN { print \"x\" > \"@DIR@/nonexistent/dir/f\" }"),
      c("redirect_directory", "BEGIN { print \"x\" > \".\" }"),
      c("redirect_empty_name", "BEGIN { print \"x\" > \"\" }"),
      c("dev_stdout", "BEGIN { print \"a\" > \"/dev/stdout\"; print \"b\" }"),
      c("dev_stderr", "BEGIN { print \"e\" > \"/dev/stderr\"; print \"o\" }"),
      c("dev_stderr_printf", r"""BEGIN { printf "e%d\n", 1 > "/dev/stderr" }"""),
      c("dev_null", "BEGIN { print \"x\" > \"/dev/null\"; print \"y\" }"),
      c("dev_fd1", "BEGIN { print \"x\" > \"/dev/fd/1\"; print \"y\" }"),
      c("dev_fd2", "BEGIN { print \"x\" > \"/dev/fd/2\" }"),
      c("stdout_stderr_streams_separate", "BEGIN { print \"o1\"; print \"e1\" > \"/dev/stderr\"; print \"o2\" }"),
      c("pipe_to_sort", "BEGIN { print \"b\" | \"sort\"; print \"a\" | \"sort\"; print \"c\" | \"sort\" }"),
      c("pipe_to_sort_close", "BEGIN { print \"b\" | \"sort\"; print \"a\" | \"sort\"; close(\"sort\"); print \"after\" }"),
      c("pipe_ordering_with_stdout", "BEGIN { print \"first\"; print \"x\" | \"cat\"; print \"last\" }"),
      c("pipe_ordering_close", "BEGIN { print \"first\"; print \"x\" | \"cat\"; close(\"cat\"); print \"last\" }"),
      c("pipe_cat_to_stderr", "BEGIN { print \"x\" | \"cat 1>&2\" }"),
      c("pipe_with_fields", "{ print $1 | \"sort -r\" } END { close(\"sort -r\"); print \"end\" }", "a\nc\nb\n"),
      c(
        "pipe_two_commands",
        "BEGIN { print \"x\" | \"cat\"; close(\"cat\"); print \"y\" | \"tr a-z A-Z\"; close(\"tr a-z A-Z\") }",
      ),
      c("pipe_command_expression", "BEGIN { c = \"tr a-z A-Z\"; print \"abc\" | c }"),
      c("pipe_printf", r"""BEGIN { printf "%s\n", "pf" | "cat" }"""),
      c(
        "pipe_to_failing_cmd_close",
        "BEGIN { print \"x\" | \"cat >/dev/null; exit 3\"; print close(\"cat >/dev/null; exit 3\") }",
      ),
      c("close_return_unopened", "BEGIN { print close(\"nothing\") }"),
      c("close_file_return", "BEGIN { print \"x\" > \"out\"; print close(\"out\") }"),
      c("close_input_cmd_status", "BEGIN { \"exit 5\" | getline; print close(\"exit 5\") }"),
      c("close_input_cmd_ok", "BEGIN { \"echo x\" | getline; print close(\"echo x\") }"),
      c("close_output_cmd_status", "BEGIN { print \"x\" | \"cat >/dev/null\"; print close(\"cat >/dev/null\") }"),
      c("close_twice", "BEGIN { print \"x\" > \"out\"; print close(\"out\"), close(\"out\") }"),
      c(
        "close_to_from",
        "BEGIN { print \"x\" > \"out\"; \"cat out\" | getline v; close(\"out\"); close(\"cat out\"); print \"[\" v \"]\" }",
      ),
      c("system_basic", "BEGIN { r = system(\"echo from-system\"); print \"r=\" r }"),
      c("system_status", "BEGIN { print system(\"exit 3\"), system(\"true\"), system(\"false\") }"),
      c("system_ordering", "BEGIN { print \"before\"; system(\"echo mid\"); print \"after\" }"),
      c("system_signal", "BEGIN { print system(\"kill -9 $$\") }"),
      c("system_sigterm", "BEGIN { print system(\"kill -15 $$\") }"),
      c("system_not_found", "BEGIN { print system(\"nosuchcommand_xyz 2>/dev/null\") }"),
      c("system_reads_stdin", "BEGIN { system(\"cat\") }", "from stdin\n"),
      c("system_after_getline_stdin", "BEGIN { getline x; print \"got\", x; system(\"cat\") }", "l1\nl2\nl3\n"),
      c("system_empty", "BEGIN { print system(\"\") }"),
      c("system_in_main", "{ system(\"echo \" $1) }", "a\nb\n"),
      c("system_output_to_file", "BEGIN { print \"x\" > \"o\"; close(\"o\"); system(\"cat o\") }"),
      c("system_flushes_awk_files", "BEGIN { print \"x\" > \"o\"; system(\"cat o\") }"),
      c("fflush_all", "BEGIN { print \"x\" > \"o\"; fflush(); system(\"cat o\") }"),
      c("fflush_named", "BEGIN { print \"x\" > \"o\"; fflush(\"o\"); system(\"cat o\") }"),
      c("fflush_unknown", "BEGIN { print fflush(\"nope\") }"),
      c("fflush_stdout", "BEGIN { print \"a\"; fflush(); print \"b\" }"),
      c("close_all_via_end", "BEGIN { print \"x\" > \"o\" } END { }", "a\n"),
      c("exit_closes_pipes", "BEGIN { print \"bye\" | \"cat\"; exit 0 }"),
      c("exit_flushes_files", "{ print $0 > \"o\" } END { while ((getline l < \"o\") > 0) n++; print n + 0 }", "a\nb\n"),
      c("output_after_close_pipe", "BEGIN { print \"a\" | \"cat\"; close(\"cat\"); print \"b\" | \"cat\" }"),
      c("stdin_dash_operand", "{ print FILENAME \":\" $0 }", "s\n", post: ["-"]),
      c("stdin_dash_between", "{ print FILENAME \":\" $0 }", "s\n", post: ["@DIR@/f", "-", "@DIR@/f"], files: fil),
      c(
        "filename_in_begin_end",
        "BEGIN { print \"[\" FILENAME \"]\" } END { print FILENAME }",
        post: [
          "@DIR@/f",
        ],
        files: fil,
      ),
      c("filename_stdin_default", "{ print \"[\" FILENAME \"]\" }", "a\n"),
      c("filename_assigned", "{ FILENAME = \"x\"; print FILENAME }", "a\nb\n"),
      c("missing_file", "{ print }", post: ["@DIR@/nonexistent"]),
      c(
        "missing_file_then_ok",
        "{ print FILENAME \": \" $0 } END { print NR }",
        post: [
          "@DIR@/nonexistent",
          "@DIR@/f",
        ],
        files: fil,
      ),
      c("directory_operand", "{ print } END { print NR }", post: ["@DIR@/d", "@DIR@/f"], files: fil, dirs: ["d"]),
      c(
        "unreadable_file",
        "{ print } END { print NR }",
        post: [
          "@DIR@/u",
          "@DIR@/f",
        ],
        files: [
          {
            name: "u",
            text: "secret\n",
          },
          {
            name: "f",
            text: "l1\n",
          },
        ],
        modes: [
          {
            name: "u",
            mode: 0,
          },
        ],
      ),
      c(
        "many_files",
        "{ print FILENAME, FNR }",
        post: [
          f"@DIR@/f{index}"
          for index in range(8)
        ],
        files: [
          {
            name: f"f{index}",
            text: f"x{index}\n",
          }
          for index in range(8)
        ],
      ),
      c("empty_file_operand", "END { print NR, FILENAME }", post: ["@DIR@/e"], files: [{name: "e", text: ""}]),
      c("symlink_operand", "{ print }", post: ["@DIR@/l"], files: fil, links: [{name: "l", target: "f"}]),
      c("operand_assign_before_file", "{ print x, $0 }", post: ["x=1", "@DIR@/f", "x=2", "@DIR@/f"], files: fil),
      c("operand_assign_escape", "{ print x }", "a\n", post: [r"x=a\tb"]),
      c("operand_assign_only_stdin", "{ print x, $0 }", "a\n", post: ["x=5"]),
      c("operand_assign_end", "END { print x }", post: ["@DIR@/f", "x=late"], files: fil),
      c("operand_assign_begin_unseen", "BEGIN { print \"[\" x \"]\" } { }", post: ["x=1", "@DIR@/f"], files: fil),
      c("operand_not_assign_has_slash", "{ print }", post: ["@DIR@/a=b"], files: [{name: "a=b", text: "eq\n"}]),
      c("operand_assign_invalid_name_is_file", "{ print }", post: ["1x=2"]),
      c("operand_assign_numeric_string", "{ print (n == 10), (n < 9) }", "a\n", post: ["n=10"]),
      c("operand_assign_fs", "{ print $2 }", "a:b\n", post: ["FS=:"]),
      c(
        "operand_assign_fs_between_files",
        "{ print $1 }",
        post: [
          "@DIR@/c",
          "FS=:",
          "@DIR@/c",
        ],
        files: [
          {
            name: "c",
            text: "a:b c\n",
          },
        ],
      ),
      c("argv_contents", "BEGIN { for (i = 0; i < ARGC; i++) print i, ARGV[i] }", post: ["p", "q=1", "r"]),
      c("argc", "BEGIN { print ARGC }", post: ["a", "b", "c"]),
      c("argv0", "BEGIN { print ARGV[0] }"),
      c("argv_modify_adds_file", "BEGIN { ARGV[1] = \"@DIR@/f\"; ARGC = 2 } { print }", files: fil),
      c("argv_var_in_options", "BEGIN { print ARGC, ARGV[1], ARGV[2] }", pre: ["-v", "x=1"], post: ["a", "b"]),
      c("environ_modify_not_passed_to_children", "BEGIN { ENVIRON[\"ZZ\"] = \"1\"; system(\"echo [$ZZ]\") }"),
      c("rstart_rlength_init", "BEGIN { print RSTART, RLENGTH }"),
      c(
        "builtin_var_defaults",
        r"""BEGIN { printf "[%s][%s][%s][%s][%s][%s][%s][%s]\n", FS, OFS, ORS, RS, SUBSEP == "\034", CONVFMT, OFMT, NF }""",
      ),
      c("nr_in_begin", "BEGIN { print NR, FNR, NF, \"[\" FILENAME \"]\" }"),
      c("rt_in_end", "END { print \"[\" RT \"]\" }", "a\nb\n"),
    ],
  )
  out
}

# Uninitialized values, errors, and option processing
pure uninitialized_and_options() -> List[Case] {
  var out: List[Case] = []
  out += family(
    "opt",
    [
      c("uninit_numeric_and_string", "BEGIN { print x + 0, \"[\" x \"]\", length(x), (x == 0), (x == \"\"), !x }"),
      c("uninit_in_output", r"""BEGIN { print x; print x + 1; printf "[%s][%d]\n", y, y }"""),
      c("uninit_compare_field", "{ print (u == $1) }", "0\n\nabc\n"),
      c("uninit_param_passes_through", "function f(p) { return p == 0 && p == \"\" } BEGIN { print f(q) }"),
      c("unset_nf_field_compare", "{ print ($3 == 0), ($3 == \"\") }", "a b\n"),
      c("assign_uninit_to_var", "BEGIN { y = x; print (y == 0), (y == \"\") }"),
    ],
  )
  out += [r("opt_version_long", ["--version"], stdin: "")]
  out += [r("opt_version_short", ["-V"], stdin: "")]
  out += [r("opt_help", ["--help"], stdin: "")]
  out += [r("opt_usage_no_args", [], stdin: "")]
  out += [r("opt_unknown_option", ["--nosuchoption", "BEGIN { print 1 }"], stdin: "")]
  out += [r("opt_unknown_short", ["-Z", "BEGIN { print 1 }"], stdin: "")]
  out += [r("opt_missing_f_arg", ["-f"], stdin: "")]
  out += [r("opt_missing_v_arg", ["-v"], stdin: "")]
  out += [r("opt_missing_F_arg", ["-F"], stdin: "")]
  out += [r("opt_f_file", ["-f", "prog.awk"], stdin: "a b\n", files: [{name: "prog.awk", text: "{ print $2 }\n"}])]
  out += [
    r(
      "opt_f_two_files",
      [
        "-f",
        "p1",
        "-f",
        "p2",
      ],
      stdin: "a b\n",
      files: [
        {
          name: "p1",
          text: "function f(x) { return x \"!\" }\n",
        },
        {
          name: "p2",
          text: "{ print f($1) }\n",
        },
      ],
    ),
  ]
  out += [r("opt_f_stdin", ["-f", "-", "@DIR@/data"], stdin: "{ print $1 }\n", files: [{name: "data", text: "x y\n"}])]
  out += [r("opt_f_missing", ["-f", "nofile.awk"], stdin: "")]
  out += [
    r("opt_f_with_program_operand_is_file", ["-f", "p", "BEGIN"], stdin: "", files: [{name: "p", text: "{ print }\n"}]),
  ]
  out += [r("opt_f_attached", ["-fp"], stdin: "a\n", files: [{name: "p", text: "{ print \"A\" $0 }\n"}])]
  out += [r("opt_f_long", ["--file=p"], stdin: "a\n", files: [{name: "p", text: "{ print \"A\" $0 }\n"}])]
  out += [r("opt_f_long_space", ["--file", "p"], stdin: "a\n", files: [{name: "p", text: "{ print \"A\" $0 }\n"}])]
  out += [r("opt_source_e", ["-e", "BEGIN { print 1 }"], stdin: "")]
  out += [r("opt_source_e_two", ["-e", "BEGIN { print 1 }", "-e", "BEGIN { print 2 }"], stdin: "")]
  out += [r("opt_source_long", ["--source=BEGIN { print 3 }"], stdin: "")]
  out += [r("opt_v_assign", ["-v", "x=5", "BEGIN { print x + 1 }"], stdin: "")]
  out += [r("opt_v_attached", ["-vx=5", "BEGIN { print x + 1 }"], stdin: "")]
  out += [r("opt_v_assign_long", ["--assign=x=7", "BEGIN { print x }"], stdin: "")]
  out += [r("opt_v_escape", ["-v", r"x=a\tb\n", "BEGIN { printf \"%s|\", x }"], stdin: "")]
  out += [r("opt_v_empty_value", ["-v", "x=", "BEGIN { print \"[\" x \"]\", length(x) }"], stdin: "")]
  out += [r("opt_v_numeric_string", ["-v", "x=10", "BEGIN { print (x < 9), (x == 10.0) }"], stdin: "")]
  out += [r("opt_v_no_equals", ["-v", "x", "BEGIN { print 1 }"], stdin: "")]
  out += [r("opt_v_bad_name", ["-v", "1x=2", "BEGIN { print 1 }"], stdin: "")]
  out += [r("opt_v_special_vars", ["-v", "OFS=-", "-v", r"ORS=!\n", "BEGIN { print 1, 2 }"], stdin: "")]
  out += [r("opt_v_nr", ["-v", "NR=10", "{ print NR }"], stdin: "a\nb\n")]
  out += [r("opt_v_multiple", ["-v", "a=1", "-v", "b=2", "BEGIN { print a + b }"], stdin: "")]
  out += [r("opt_v_keyword_name", ["-v", "if=1", "BEGIN { print 1 }"], stdin: "")]
  out += [r("opt_v_function_name", ["-v", "f=1", "function f() { } BEGIN { print 1 }"], stdin: "")]
  out += [r("opt_F_regex_special_ere", ["-F", "[,;]", "{ print $2 }"], stdin: "a,b;c\n")]
  out += [r("opt_F_long", ["--field-separator=:", "{ print $2 }"], stdin: "a:b\n")]
  out += [r("opt_F_long_space", ["--field-separator", ":", "{ print $2 }"], stdin: "a:b\n")]
  out += [r("opt_double_dash", ["--", "{ print $1 }"], stdin: "a b\n")]
  out += [
    r("opt_double_dash_then_dash_prog", ["-F:", "--", "{ print $2 }", "@DIR@/f"], files: [{name: "f", text: "a:b\n"}]),
  ]
  out += [r("opt_options_after_program_are_files", ["{ print }", "-F:"], stdin: "", files: [])]
  out += [r("opt_posix", ["--posix", "BEGIN { print 1 }"], stdin: "")]
  out += [r("opt_traditional", ["--traditional", "BEGIN { print 1 }"], stdin: "")]
  out += [r("opt_short_c", ["-c", "BEGIN { print 1 }"], stdin: "")]
  out += [r("opt_re_interval", ["--re-interval", "BEGIN { print (\"aa\" ~ /^a{2}$/) }"], stdin: "")]
  out += [r("opt_use_lc_numeric", ["--use-lc-numeric", "BEGIN { print 1 }"], stdin: "")]
  out += [r("opt_non_decimal_data", ["-n", "{ print $1 + 0 }"], stdin: "0x10\n011\n")]
  out += [r("opt_non_decimal_data_long", ["--non-decimal-data", "{ print $1 + 0 }"], stdin: "0x10\n011\n")]
  out += [r("opt_characters_as_bytes", ["-b", "{ print length($0) }"], stdin: "é\n")]
  out += [r("opt_lint", ["--lint", "BEGIN { print 1 }"], stdin: "")]
  out += [r("opt_dump_variables", ["-d", "BEGIN { print 1 }"], stdin: "")]
  out += [r("opt_sandbox", ["-S", "BEGIN { system(\"echo hi\") }"], stdin: "")]
  out += [r("opt_sandbox_getline", ["--sandbox", "BEGIN { \"echo\" | getline }"], stdin: "")]
  out += [r("opt_sandbox_redirect", ["--sandbox", "BEGIN { print 1 > \"x\" }"], stdin: "")]
  out += [r("opt_optimize", ["-O", "BEGIN { print 1 }"], stdin: "")]
  out += [r("opt_profile", ["--profile=prof.out", "BEGIN { print 1 }"], stdin: "")]
  out += [r("opt_debug", ["-D", "BEGIN { print 1 }"], stdin: "")]
  out += [r("opt_load_ext", ["-l", "nosuchext", "BEGIN { print 1 }"], stdin: "")]
  out += [r("opt_include", ["-i", "nosuchinc", "BEGIN { print 1 }"], stdin: "")]
  out += [r("opt_exec", ["-E", "p"], stdin: "", files: [{name: "p", text: "BEGIN { print 9 }\n"}])]
  out += [r("opt_bignum", ["-M", "BEGIN { print 2^100 }"], stdin: "")]
  out += [r("opt_ignorecase", ["-i", "BEGIN { print 1 }"], stdin: "")]
  out += [r("opt_stdin_default_program_missing", ["-v", "x=1"], stdin: "")]
  out += [r("opt_prog_empty_string", [""], stdin: "a\n")]
  out += [r("opt_prog_whitespace_only", ["  \n  "], stdin: "a\n")]
  out += [r("opt_dash_as_program_operand", ["-"], stdin: "")]
  out += [r("opt_no_input_files_begin_only_no_read", ["BEGIN { print 1 }", "@DIR@/nonexistent"], stdin: "")]
  out += [r("opt_end_reads_nonexistent", ["END { print NR }", "@DIR@/nonexistent"], stdin: "")]
  out
}

# Expression grammar quirks: unary versus binary operators, concatenation,
# non-associative operators, increment placement and getline precedence.
pure grammar() -> List[Case] {
  var out: List[Case] = []
  out += family(
    "gram",
    [
      c("concat_minus_space", "BEGIN { print 1 \" \" -1 }"),
      c("concat_minus_tight", "BEGIN { print 1 -1 }"),
      c("concat_str_minus", "BEGIN { print \"a\" -1 }"),
      c("concat_var_minus", "BEGIN { x = 5; print x -1, x \" \" -1, x \" \" -x }"),
      c("concat_plus", "BEGIN { print 2 \" \" +1 }"),
      c("concat_neg_start", "BEGIN { print -1 \" \" -1 }"),
      c("concat_not", "BEGIN { x = 0; print 1 !x }"),
      c("concat_not_space", "BEGIN { print 1 ! 2 }"),
      c("concat_then_compare", "BEGIN { print 1 2 == 12, (1 2) == 12 }"),
      c("concat_in_add", "BEGIN { print 1 + 2 3, 1 2 + 3 }"),
      c("pow_neg", "BEGIN { print -2 ^ 2, 2 ^ -2, !2 ^ 2, 2 ^ 3 ^ 2, -2 ^ -2 }"),
      c("neg_chain", "BEGIN { print 1 - -1, - - 1, !-1, !!2, -!0 }"),
      c("incr_forms", "BEGIN { x = 1; print x++ + ++x, x }"),
      c("incr_plus_plus", "BEGIN { x = 1; y = 2; print x+++y, x, y }"),
      c("incr_minus_minus", "BEGIN { x = 5; y = 2; print x---y, x, y }"),
      c("incr_field", "{ i = 1; print $i++, i; print $++i, i }", "a b c\n"),
      c("field_incr_vs_postfix", "{ print $1++ + 1, $1 }", "5 x\n"),
      c("field_forms", "{ print $ NF, $NF - 1, $(NF) - 1, -$1, $1^2, $NF^2 }", "3 4\n"),
      c("field_neg_literal", "{ print $-0 }", "a\n"),
      c("field_of_field", "{ print $$1 }", "2 b c\n"),
      c("field_dollar_incr_then", "{ n = 1; print $n++ }", "7 8\n"),
      c("match_in_assign", "BEGIN { a = \"x\" ~ \"x\"; print a }"),
      c("match_chain_error", "BEGIN { print \"a\" ~ \"a\" ~ 1 }"),
      c("equals_chain_error", "BEGIN { print 1 == 1 == 1 }"),
      c("noteq_chain_error", "BEGIN { print 1 != 2 != 3 }"),
      c("lt_gt_mix_parenthesized", "BEGIN { print (1 < 2) (3 > 2), (1 < 2) + (3 > 2) }"),
      c("ternary_in_print_paren", "BEGIN { print (1 > 2 ? \"a\" : \"b\") }"),
      c("ternary_nested_right", "BEGIN { print 1 ? 2 : 3 ? 4 : 5, 0 ? 2 : 0 ? 4 : 5 }"),
      c("ternary_assign_else", "BEGIN { 0 ? a = 1 : b = 2; print a \"|\" b }"),
      c("ternary_in_concat", "BEGIN { print \"x\" (1 ? \"y\" : \"z\") \"w\" }"),
      c("ternary_with_regex", "{ print ($0 ~ /a/ ? \"has\" : \"no\") }", "abc\nxyz\n"),
      c("length_forms", "{ print length \"x\", length + 1, length(), length($0) }", "abcd\n"),
      c("length_space_paren", "{ print length ($0) }", "abcd\n"),
      c("length_in_condition", "length > 2 { print \"long\" } length { print \"nonempty\" }", "ab\nabc\n\n"),
      c("in_postfix_cmp", "BEGIN { a[1]; print 1 in a == 1, (1 in a) == 1, 1 in a ? \"y\" : \"n\" }"),
      c("in_with_concat", "BEGIN { a[\"12\"]; print 1 2 in a }"),
      c("in_with_add", "BEGIN { a[3]; print 1 + 2 in a }"),
      c("in_multi_paren", "BEGIN { a[1, 2]; print ((1, 2) in a), (1, 2) in a }"),
      c("not_in", "BEGIN { a[1]; print !(2 in a), ! 2 in a }"),
      c("in_chain_error", "BEGIN { a[1]; b[1]; print 1 in a in b }"),
      c("assign_in_cond", "BEGIN { if ((x = 5) > 3) print \"big\", x }"),
      c("assign_right_assoc", "BEGIN { a = b = 3; a += b -= 1; print a, b }"),
      c("assign_to_field_expr", "{ $(1 + 1) = \"X\"; print }", "a b c\n"),
      c("assign_field_concat_rhs", "{ $2 = $2 \"!\"; print }", "a b c\n"),
      c("compound_assign_field", "{ $1 += 5; $2 *= 2; print }", "1 2\n"),
      c("pre_incr_array_in_cond", "BEGIN { if (++a[\"x\"] == 1) print \"first\" }"),
      c("regex_as_division", "BEGIN { x = 6; y = 3; print x / y, x/y/1 }"),
      c("regex_after_paren", "BEGIN { x = 8; print (x) / 2 }"),
      c("regex_literal_in_match_call", "BEGIN { print match(\"xay\", /a/) }"),
      c("regex_with_slash_in_bracket", "/[/]/ { print \"slash\" }", "a/b\nxyz\n"),
      c("regex_with_escaped_slash", r"""/a\/b/ { print "m" }""", "a/b\n"),
      c("regex_empty", "// { print \"all\" }", "x\n"),
      c("regex_div_equals_ambiguity", "BEGIN { x = 8; x /= 2; print x }"),
      c("regex_starts_with_equals", "$0 ~ /=x/ { print \"eq\" }", "=x\n"),
      c("string_escapes", r"""BEGIN { print "a\tb\nc\\d\"e\/f\101\x41" }"""),
      c("string_newline_escape_continuation", "BEGIN { print \"ab\\\ncd\" }"),
      c("backslash_continuation", "BEGIN { x = 1 + \\\n 2; print x }"),
      c("comment_after_continuation", "BEGIN { print 1 # c\n print 2 }"),
      c("semicolon_optional_newline", "BEGIN { x = 1\n y = 2\n print x + y }"),
      c("if_else_chain", "BEGIN { x = 2; if (x == 1) print \"one\"; else if (x == 2) print \"two\"; else print \"other\" }"),
      c("if_else_newline", "BEGIN { x = 2\n if (x == 1)\n print \"one\"\n else\n print \"other\" }"),
      c("if_no_braces_semicolon_else", "BEGIN { if (0) print \"a\"; else print \"b\" }"),
      c("while_loop", "BEGIN { while (i < 3) { print i; i++ } }"),
      c("do_while", "BEGIN { do { print i; i++ } while (i < 3) }"),
      c("do_while_once", "BEGIN { do print \"once\"; while (0) }"),
      c("for_empty_parts", "BEGIN { for (;;) { if (++i > 3) break }; print i }"),
      c("for_continue", "BEGIN { for (i = 0; i < 5; i++) { if (i % 2) continue; printf \"%d \", i }; print \"\" }"),
      c("nested_break", "BEGIN { for (i = 0; i < 3; i++) for (j = 0; j < 3; j++) { if (j == 1) break; print i, j } }"),
      c("break_outside_loop", "BEGIN { break }"),
      c("continue_outside_loop", "BEGIN { continue }"),
      c("while_newline_body", "BEGIN { while (i < 2)\n i++\n print i }"),
      c("empty_statement_forms", "BEGIN { ; ; x = 1; ; print x }"),
      c("block_in_block", "BEGIN { { { print \"deep\" } } }"),
      c("action_without_braces_error", "BEGIN print 1"),
      c("getline_prec_cmd_concat", "BEGIN { \"echo a\" \"b\" | getline x; print x }"),
      c("getline_prec_add", "BEGIN { \"echo 5\" | getline x; print x + 1 }"),
      c("getline_unary_prec", "BEGIN { while (\"echo a; echo b\" | getline x) n++; print n }"),
      c("getline_lt_prec_compare", "BEGIN { print (getline x < \"nonexistent\") }"),
      c("getline_var_then_field_assign", "{ getline x; $0 = x; print NF }", "a\nb c d\n"),
      c("printf_parens_with_redirect_gt", r"""BEGIN { printf("%d\n", 1 > 2) }"""),
      c("print_paren_comparison", "BEGIN { print (1)(2), (1)+(2) }"),
      c("print_comma_newline", "BEGIN { print 1,\n 2 }"),
      c("and_newline", "BEGIN { if (1 &&\n 1) print \"ok\" }"),
      c("or_newline", "BEGIN { if (0 ||\n 1) print \"ok\" }"),
      c("comma_in_call_newline", "BEGIN { print substr(\"hello\",\n 2, 3) }"),
      c("keyword_as_var_error", "BEGIN { if = 1 }"),
      c("builtin_as_var_error", "BEGIN { length = 1 }"),
      c("getline_as_var_error", "BEGIN { getline = 1 }"),
      c("missing_brace_error", "BEGIN { print 1"),
      c("extra_brace_error", "BEGIN { print 1 } }"),
      c("unterminated_regex_error", "BEGIN { print /abc }"),
      c("unterminated_string_error", "BEGIN { print \"abc }"),
      c("bad_char_error", "BEGIN { print @ }"),
      c("lone_operator_error", "BEGIN { print + }"),
      c("missing_paren_error", "BEGIN { print (1 + 2 }"),
      c("unbalanced_bracket_error", "BEGIN { a[1 = 2 }"),
      c("else_without_if_error", "BEGIN { else print 1 }"),
      c("empty_regex_group_error", "/(/ { print }", "a\n"),
      c("regex_unmatched_bracket_error", "/[a/ { print }", "a\n"),
      c("regex_bad_interval", "/a{2,1}/ { print }", "a\n"),
      c("regex_star_start", "/*a/ { print \"m\" }", "a\n*a\n"),
      c("regex_plus_start", "/+a/ { print \"m\" }", "a\n+a\n"),
      c("regex_dynamic_unmatched_paren", "BEGIN { print match(\"a\", \"(\") }"),
      c("dollar_nan_field", "BEGIN { print $(log(-1)) \"x\" }"),
    ],
  )
  out
}

# Regular expressions: matching semantics of the ERE engine inside awk.
pure regular_expressions() -> List[Case] {
  var out: List[Case] = []
  let expressions = [
    {name: "literal", pattern: "abc"},
    {name: "dot", pattern: "a.c"},
    {name: "star", pattern: "a*c"},
    {name: "plus", pattern: "a+c"},
    {name: "question", pattern: "ab?c"},
    {name: "alt", pattern: "abc|foo"},
    {name: "group_alt", pattern: "(a|f)(b|o)"},
    {name: "anchor_start", pattern: "^a"},
    {name: "anchor_end", pattern: "c$"},
    {name: "anchor_both", pattern: "^ac$"},
    {name: "class_alpha", pattern: "[[:alpha:]]+ [[:alpha:]]+"},
    {name: "class_digit", pattern: "[[:digit:]]+"},
    {name: "class_space", pattern: "[[:space:]]"},
    {name: "class_upper", pattern: "^[[:upper:]]+$"},
    {name: "class_punct", pattern: "[[:punct:]]"},
    {name: "class_alnum_neg", pattern: "[^[:alnum:]]"},
    {name: "class_blank", pattern: "[[:blank:]]x"},
    {name: "class_word", pattern: r"\w+"},
    {name: "class_nonword", pattern: r"\W"},
    {name: "class_space_esc", pattern: r"\s"},
    {name: "class_nonspace", pattern: r"\S+ \S+"},
    {name: "word_boundary", pattern: r"\<foo\>"},
    {name: "word_boundary_y", pattern: r"\yfoo\y"},
    {name: "not_boundary", pattern: r"\Boo"},
    {name: "bracket_range", pattern: "[a-c]+$"},
    {name: "bracket_neg", pattern: "^[^a-c]"},
    {name: "bracket_close_first", pattern: "[]]"},
    {name: "bracket_neg_close", pattern: "[^]a]x"},
    {name: "bracket_dash_last", pattern: "a[b-]b"},
    {name: "bracket_dash_first", pattern: "a[-b]b"},
    {name: "bracket_caret_not_first", pattern: "[a^]"},
    {name: "bracket_backslash", pattern: r"a[\\]b"},
    {name: "bracket_escaped_close", pattern: r"a[\]]b"},
    {name: "bracket_dot_literal", pattern: "a[.]c"},
    {name: "bracket_star_literal", pattern: "[*]"},
    {name: "interval_exact", pattern: "^a{2}$"},
    {name: "interval_range", pattern: "^a{2,3}$"},
    {name: "interval_open", pattern: "^a{2,}$"},
    {name: "interval_zero", pattern: "^a{0}c"},
    {name: "interval_group", pattern: "(ab){2}"},
    {name: "escaped_dot", pattern: r"a\.c"},
    {name: "escaped_plus", pattern: r"a\+c"},
    {name: "escaped_dollar", pattern: r"\$$"},
    {name: "escaped_caret", pattern: r"^\^"},
    {name: "escaped_bracket", pattern: r"\[x\]"},
    {name: "escaped_backslash", pattern: r"a\\b"},
    {name: "tab_escape", pattern: r"\t"},
    {name: "newline_escape_none", pattern: r"\n"},
    {name: "dot_matches_tab", pattern: "tab.here"},
    {name: "star_after_group", pattern: "(ab)*c"},
    {name: "nested_group", pattern: "((a)b)c"},
    {name: "empty_alt_branch", pattern: "a(|b)c"},
    {name: "anchor_middle", pattern: "a^b"},
    {name: "dollar_middle", pattern: "a$b"},
    {name: "case_sensitive", pattern: "ABC"},
    {name: "backref_literal", pattern: r"\1"},
    {name: "brace_literal", pattern: "a{"},
    {name: "brace_literal_close", pattern: "a}"},
    {name: "brace_comma_literal", pattern: "a{,2}"},
    {name: "question_star_combo", pattern: "a*?c"},
    {name: "double_plus", pattern: "a++c"},
    {name: "star_after_anchor", pattern: "^*"},
    {name: "paren_star", pattern: "(*a)"},
    {name: "alternation_longest", pattern: "a|ab|abc"},
    {name: "dot_star_greedy", pattern: "a.*c"},
    {name: "space_class_vs_literal", pattern: "foo bar"},
    {name: "percent_slash_chars", pattern: "[/%]"},
    {name: "equiv_class", pattern: "[[=a=]]"},
    {name: "collating", pattern: "[[.a.]]"},
    {name: "nested_bracket_class_range", pattern: "[[:digit:]a-c]"},
  ]
  out += family("rx", [c(name, rx_program(pattern), rxi) for {name, pattern} in expressions])
  out += family(
    "rxdyn",
    [
      c(
        "dynamic_string",
        r"""BEGIN { r = "a.c"; if ("abc" ~ r) print "y"; if ("a.c" ~ "a\\.c") print "y2"; if ("abc" ~ "a\\.c") print "bad" }""",
      ),
      c("dynamic_from_field", "$1 ~ $2 { print \"match\" } !($1 ~ $2) { print \"no\" }", "abc b+\nabc x\n"),
      c("dynamic_anchor", "BEGIN { if (\"abc\" ~ \"^\" \"a\") print \"y\" }"),
      c("dynamic_number", "BEGIN { if (12345 ~ 34) print \"y\"; if (12345 ~ 1.5) print \"bad\" }"),
      c("dynamic_empty", "BEGIN { if (\"abc\" ~ \"\") print \"empty matches\" }"),
      c("dynamic_backslash_dot", r"""BEGIN { s = "a.b"; n = gsub("\\.", "-", s); print n, s }"""),
      c("dynamic_class_in_string", "BEGIN { s = \"a1b2\"; gsub(\"[[:digit:]]\", \"#\", s); print s }"),
      c("dynamic_dollar_in_string", r"""BEGIN { s = "a$b"; sub("\\$", "S", s); print s }"""),
      c("dynamic_caret_literal", r"""BEGIN { s = "a^b"; sub("\\^", "C", s); print s }"""),
      c("dynamic_slash", "BEGIN { s = \"a/b\"; sub(\"/\", \"|\", s); print s }"),
      c("dynamic_newline", r"""BEGIN { s = "a\nb"; if (s ~ "a\nb") print "nl"; if (s ~ /a.b/) print "dot-nl" }"""),
      c("dynamic_regex_special_fs", "BEGIN { n = split(\"a.b|c\", p, \"[.|]\"); print n, p[1], p[2], p[3] }"),
      c("dynamic_longest_leftmost_sub", "BEGIN { s = \"xaaay\"; sub(/a+/, \"<&>\", s); print s }"),
      c(
        "dynamic_match_rstart_rlength_zero_width",
        "BEGIN { print match(\"abc\", /$/), RSTART, RLENGTH; print match(\"abc\", /^/), RSTART, RLENGTH }",
      ),
      c("gsub_zero_width_between", "BEGIN { s = \"abc\"; gsub(//, \"-\", s); print s }"),
      c("gsub_star_empty_boundaries", "BEGIN { s = \"baaac\"; gsub(/a*/, \"X\", s); print s }"),
      c("gsub_caret_multiple", r"""BEGIN { s = "a\na"; gsub(/^a/, "X", s); print s }"""),
      c("gsub_dollar_multiple", r"""BEGIN { s = "a\na"; gsub(/a$/, "X", s); print s }"""),
      c("regex_newline_in_record_dot", "BEGIN { RS = \"\"; } { print ($0 ~ /a.b/), ($0 ~ /^b/), ($0 ~ /a$/) }", "a\nb\n"),
      c("regex_utf8_dot_length", "BEGIN { s = \"héé\"; gsub(/./, \"x\", s); print s }"),
      c("regex_utf8_class", "BEGIN { s = \"añb\"; print match(s, /[ñ]/), RSTART, RLENGTH }"),
      c("regex_case_insensitive_var_absent", "BEGIN { IGNORECASE = 1; print (\"ABC\" ~ /abc/) }"),
    ],
  )
  out
}

# Subscript order of for-in loops follows the hash tables GNU awk keeps.
pure for_in_order() -> List[Case] {
  var out: List[Case] = []
  let negative_first = ["-7", @naturals[..40]]
  out += [order_case("strings_small", words[..9])]
  out += [order_case("strings_39", words[..39])]
  out += [order_case("strings_grows_at_143", words[..143])]
  out += [order_case("strings_200", words[..200])]
  out += [
    order_case(
      "strings_with_deletes",
      words[..60],
      deletes: [
        words[index]
        for index in range(5, 60)
        if (index - 5) % 3 == 0
      ],
    ),
  ]
  out += [order_case("strings_grown_then_deleted", words[..160], deletes: words[..150])]
  out += [order_case("naturals_ascending", naturals[..60])]
  out += [order_case("negative_first", negative_first)]
  out += [order_case("negative_first_with_strings", [@negative_first[..10], @words[..6], @negative_first[10..20]])]
  out += [order_case("natural_first_with_negatives", [@naturals[..10], "-3", "-40", "-500", @naturals[10..20]])]
  out += [order_case("natural_first_with_strings", [@naturals[..10], @words[..5], @naturals[10..20]])]
  out += [order_case("zero_padded", ["01", "1", "001", "10", "2"])]
  out += [order_case("floats", ["1.5", "2", "1", "2.5"])]
  out += [order_case("mixed_string_first", [@words[..3], @naturals[..12]])]
  out += [
    c(
      "ord_delete_all_then_reinsert",
      "BEGIN { for (i = 1; i <= 5; i++) a[\"k\" i]; delete a; a[3]; a[1]; a[2]; for (x in a) printf \"%s \", x; print \"\" }",
    ),
  ]
  out += [
    c(
      "ord_emptied_by_deletes",
      "BEGIN { a[\"x\"]; a[\"y\"]; delete a[\"x\"]; delete a[\"y\"]; a[2]; a[1]; for (x in a) printf \"%s \", x; print \"\" }",
    ),
  ]
  out += [
    c(
      "ord_numeric_subscript_from_arithmetic",
      "BEGIN { for (i = 10; i > 0; i--) a[i * 2]; for (x in a) printf \"%s \", x; print \"\" }",
    ),
  ]
  out += [
    c(
      "ord_asort_destination",
      "BEGIN { a[\"z\"] = 3; a[\"y\"] = 1; a[\"x\"] = 2; n = asort(a, b); for (k in b) printf \"%s=%s \", k, b[k]; print n }",
    ),
  ]
  out += [
    c("ord_split_result", "BEGIN { n = split(\"c b a d e f g h i j k\", p); for (k in p) printf \"%s \", k; print n }"),
  ]
  out += [
    c(
      "ord_environ_like",
      "BEGIN { a[\"PATH\"]; a[\"HOME\"]; a[\"USER\"]; a[\"SHELL\"]; a[\"LANG\"]; for (k in a) printf \"%s \", k; print \"\" }",
    ),
  ]
  out
}

# More order stress: interleaved inserts and deletes over random subscripts.
pure mixed_order() -> List[Case] {
  var index = 0
  let out: List[Case] = collect {
    for {first, gone, later} in mixed_orders {
      yield c(f"ord_mixed_{index}", mixed_order_program(first, gone, later))
      index += 1
    }
  }
  out
}

# Input that is not valid UTF-8 (a Latin-1 byte, a lone continuation byte).
pure invalid_utf8() -> List[Case] {
  var out: List[Case] = []
  out += family(
    "bin",
    [
      c("length", "{ print length($0), NF }", binary: b"caf\xe9 x\nabc\n"),
      c("passthrough", "{ print }", binary: b"caf\xe9\n\x80abc\xff\n"),
      c("fields", "{ print $1 }", binary: b"caf\xe9 x\n"),
      c("substr", "{ print substr($0, 4, 1) }", binary: b"caf\xe9 x\n"),
      c("toupper", "{ print toupper($0) }", binary: b"caf\xe9 x\n"),
      c("gsub_dot", "{ n = gsub(/./, \"x\"); print n, $0 }", binary: b"a\xe9b\n"),
      c("match_class", "{ print match($0, /[a-z]+/), RLENGTH }", binary: b"ab\xe9cd\n"),
      c("printf_s", r"""{ printf "[%5s]\n", $0 }""", binary: b"\xe9\n"),
      c("index", "{ print index($0, \"c\") }", binary: b"\xe9c\n"),
      c("split_chars", "{ n = split($0, p, \"\"); print n }", binary: b"a\xe9b\n"),
      c("nul_bytes", "{ print length($0), NF }", binary: b"a\0b c\n"),
      c("nul_field_sep", r"""BEGIN { FS = "\0" } { print NF }""", binary: b"a\0b\n"),
      c("print_nul", r"""BEGIN { printf "a%cb\n", 0 }"""),
      c("nul_in_string_compare", "{ print ($0 == \"a\") }", binary: b"a\0\n"),
      c("program_file_binary_args", "{ print $1 }", binary: b"x\xe9 y\n", pre: ["-F", " "]),
    ],
  )
  out
}

# Second pass: lexical corners, special variables, field and record edges.
pure second_pass() -> List[Case] {
  var out: List[Case] = []
  out += family(
    "lex",
    [
      c("number_forms", "BEGIN { print 1., .5, 1e2, 1E-2, 0.1e1, 100e-2 }"),
      c("number_exp_incomplete", "BEGIN { print 1e, 2 }"),
      c("number_exp_sign_incomplete", "BEGIN { print 1e+ }"),
      c("number_hex_literal", "BEGIN { print 0x1F, 0Xa, 0x }"),
      c("number_octal_literal", "BEGIN { print 010, 08, 0777 }"),
      c("number_big_integer", "BEGIN { print 2^53, 2^53 + 1, 2^64, 1e30 }"),
      c("number_leading_dot_concat", "BEGIN { print 1 .5 }"),
      c("number_double_dot", "BEGIN { print 1.2.3 }"),
      c("string_escapes_all", r"""BEGIN { printf "%s|\a|\b|\f|\v|\r|\\|\"|\/|\101|\x41\n", "s" }"""),
      c("string_unknown_escape", r"""BEGIN { print "a\qb" }"""),
      c("string_octal_overflow", r"""BEGIN { print "\400" }"""),
      c("string_hex_long", r"""BEGIN { print "\x414" }"""),
      c("string_trailing_backslash", "BEGIN { print \"a\\\n\" }"),
      c("regex_escape_slash", r"""/a\/b/ { print "m" }""", "a/b\n"),
      c("regex_in_condition_value", "{ x = /b/; print x }", "abc\nxyz\n"),
      c("regex_as_arg_to_user_fn", "function f(v) { return v } { print f(/b/) }", "abc\nxyz\n"),
      c("regex_negated_group", "!/a|b/ { print }", "a\nc\nb\nd\n"),
      c("comment_in_rules", "# top\nBEGIN { # c\n print 1 # d\n}\n# e\n"),
      c("semicolons_between_rules", "BEGIN { print 1 }; BEGIN { print 2 };"),
      c("rule_separated_by_newline", "BEGIN { print 1 }\n\n\nEND { print 2 }", "x\n"),
      c("pattern_then_newline_brace", "/x/\n{ print \"b\" }", "x\n"),
      c("brace_after_pattern_newline_error", "BEGIN\n{ print 1 }"),
      c("keyword_func_name_error", "function if() { }"),
      c("ident_with_digits_underscore", "BEGIN { a_1 = 3; _b = 4; print a_1 + _b }"),
      c("dollar_var_forms", "{ i = 2; print $i, $(i+1), $NF, $(NF-1) }", "a b c d\n"),
      c("dollar_string_index", "{ print $\"2\" }", "a b c\n"),
      c("dollar_float_index", "{ print $1.9, $(1.1) }", "a b c\n"),
      c("unary_plus_string", "BEGIN { x = \"3x\"; print +x, -x, !x }"),
      c("not_string_zero", "BEGIN { print !\"0\", !\"\", !0, !\"a\" }"),
      c("compare_string_constant_numeric", "{ print ($1 == 10), ($1 == \"10\"), ($1 < 9) }", "10.0\n"),
      c("uninit_compare_both", "BEGIN { print (x == 0), (x == \"\"), (x < 1) }"),
      c("concat_assoc", "BEGIN { print 1 \" \" 2 + 3 \" \" 4 }"),
      c("exponent_assoc", "BEGIN { print 2^3^2, -2^2, (-2)^2, 2**3, 2**-1 }"),
      c("exponent_assign_star_star", "BEGIN { x = 2; x **= 3; print x }"),
      c("modulo_negative_float", "BEGIN { print -7 % 3, 7 % -3, 5.5 % 2 }"),
      c("increment_precedence", "BEGIN { x = 1; print x++ + ++x, x }"),
      c("in_operator_parenthesized_subscript", "BEGIN { a[1,2] = 1; print ((1,2) in a), (1 in a) }"),
      c("ternary_right_assoc_chain", "BEGIN { print 1 ? 2 : 3 ? 4 : 5, 0 ? 2 : 0 ? 4 : 5 }"),
      c("logical_short_circuit_side_effect", "BEGIN { x = 0; 0 && (x = 1); 1 || (x = 2); print x }"),
      c("regex_match_precedence_not", "BEGIN { print !\"a\" ~ \"0\", ! (\"a\" ~ \"a\") }"),
      c("print_gt_comparison_in_parens", "BEGIN { print (2 > 1) }"),
      c("print_ternary_gt", "BEGIN { print 2 > 1 ? \"y\" : \"n\" }"),
      c("getline_not_at_statement_start_error", "BEGIN { x = getline < \"/dev/null\" + 1; print x }"),
      c("long_line_field_count", "BEGIN { for (i = 0; i < 20000; i++) printf \"f%d \", i; print \"\" }", post: []),
      c("delete_statement_forms", "BEGIN { a[1]; a[2]; delete a[1]; delete a; print length(a) }"),
      c("while_assign_condition", "BEGIN { while ((x += 2) < 7) print x }"),
      c("for_in_with_parens", "BEGIN { a[\"k\"]; for ((k) in a) print k }"),
      c("for_in_parenthesized_array", "BEGIN { a[\"k\"]; for (k in (a)) print k }"),
      c("getline_var_in_for_condition", "BEGIN { while ((\"echo 1; echo 2\" | getline v) > 0) s += v; print s }"),
      c("printf_no_args_error", "BEGIN { printf }"),
      c("print_empty_parens", "BEGIN { print () }"),
      c("printf_empty_parens", "BEGIN { printf() }"),
      c("print_parens_then_expr", "BEGIN { print (1)(2) }"),
      c("print_parens_list_then_expr_error", "BEGIN { print (1,2)(3) }"),
      c("print_parenthesized_list_redirect", "BEGIN { print(\"a\", \"b\") > \"/dev/stdout\" }"),
      c("exit_code_expression", "BEGIN { exit 1 + 2 }"),
      c("exit_in_end_keeps_code", "END { exit 4 } ", "x\n"),
      c("exit_in_begin_runs_end", "BEGIN { exit 3 } END { print \"end\" }"),
      c("exit_no_arg_in_end_after_code", "BEGIN { exit 5 } END { exit }"),
      c("exit_negative", "BEGIN { exit -1 }"),
      c("exit_large", "BEGIN { exit 256 + 7 }"),
      c("exit_string", "BEGIN { exit \"3x\" }"),
    ],
  )
  out += family(
    "sv",
    [
      c("nf_assign_grow", "{ NF = 5; print; print NF }", "a b\n"),
      c("nf_assign_shrink", "{ NF = 1; print; print NF }", "a b c\n"),
      c("nf_assign_zero", "{ NF = 0; print \"[\" $0 \"]\"; print NF }", "a b c\n"),
      c("nf_assign_negative", "{ NF = -1 }", "a b\n"),
      c("nf_field_beyond", "{ $7 = \"x\"; print; print NF }", "a b\n"),
      c("nf_decrement_rebuild", "{ $0 = \"a  b   c\"; NF--; print }"),
      c("ofs_rebuild_on_assign_field", "BEGIN { OFS = \"-\" } { $1 = $1; print }", "a b c\n"),
      c("ofs_no_rebuild_untouched", "BEGIN { OFS = \"-\" } { print; print $1, $2 }", "a b c\n"),
      c("ofs_change_after_rebuild", "{ $1 = $1; OFS = \"-\"; print; $1 = $1; print }", "a b c\n"),
      c("ors_print_vs_printf", r"""BEGIN { ORS = "|" } { print; printf "%s", "p" } END { printf "\n" }""", "a\nb\n"),
      c("rs_assign_mid_stream", "{ print NR \":\" $0; RS = \";\" }", "a\nb;c;d\n"),
      c("fs_assign_applies_next_record", "{ FS = \":\"; print $1 }", "a:b c\nd:e f\n"),
      c("fs_single_space_vs_regex", "BEGIN { FS = \"[ ]\" } { print NF }", " a  b \n"),
      c("fs_tab", r"""BEGIN { FS = "\t" } { print NF, $2 }""", "a\t\tb\n"),
      c("fs_pipe_char", "BEGIN { FS = \"|\" } { print $2 }", "a|b|c\n"),
      c("fs_backslash_pipe", r"""BEGIN { FS = "\\|" } { print $2 }""", "a|b|c\n"),
      c("fs_empty_chars", "BEGIN { FS = \"\" } { print NF, $2 }", "abc\n"),
      c("fs_caret_literal", "BEGIN { FS = \"^\" } { print $2 }", "a^b\n"),
      c("fs_dot_literal_single", "BEGIN { FS = \".\" } { print $2 }", "a.b\n"),
      c("fs_regex_leading_empty", "BEGIN { FS = \",+\" } { print NF, $1 }", ",,a,b\n"),
      c("nr_assign", "NR == 2 { NR = 10 } { print NR, FNR }", "a\nb\nc\n"),
      c(
        "fnr_reset_second_file",
        "{ print FILENAME, NR, FNR }",
        post: [
          "@DIR@/a",
          "@DIR@/b",
        ],
        files: [
          {
            name: "a",
            text: "1\n2\n",
          },
          {
            name: "b",
            text: "3\n",
          },
        ],
      ),
      c("rstart_after_failed_match", "BEGIN { match(\"abc\", /b/); match(\"abc\", /z/); print RSTART, RLENGTH }"),
      c(
        "subsep_assign_in_loop",
        "BEGIN { a[1,2]; SUBSEP = \":\"; a[3,4]; for (k in a) n++; print n; print ((3,4) in a), ((1,2) in a) }",
      ),
      c(
        "convfmt_assign_effect_in_concat",
        "BEGIN { CONVFMT = \"%.2f\"; x = 3.14159; y = x \"\"; print y; a[x] = 1; for (k in a) print k }",
      ),
      c("ofmt_integers_unaffected", "BEGIN { OFMT = \"%.2f\"; print 3, 3.14159, 1e6, 1e20 }"),
      c(
        "environ_iteration_key_present",
        "BEGIN { print (\"MYVAR\" in ENVIRON), ENVIRON[\"MYVAR\"] }",
        environment: [
          {
            name: "MYVAR",
            value: "v1",
          },
        ],
      ),
      c("argv_zero_and_count", "BEGIN { print ARGV[0], ARGC }"),
      c("argv_delete_skips", "BEGIN { delete ARGV[1] } { print }", "stdin\n", post: ["@DIR@/nope"]),
      c("argv_empty_string_skipped", "BEGIN { ARGV[1] = \"\" } { print }", "stdin\n", post: ["@DIR@/nope"]),
      c("argc_decrease", "BEGIN { ARGC = 1 } { print }", "stdin\n", post: ["@DIR@/nope"]),
      c("rlength_after_match_utf8", "BEGIN { match(\"héllo wörld\", /w.r/); print RSTART, RLENGTH }"),
      c(
        "filename_in_begin_getline",
        "BEGIN { getline; print FILENAME, $0 }",
        post: [
          "@DIR@/a",
        ],
        files: [
          {
            name: "a",
            text: "x\n",
          },
        ],
      ),
      c("nf_in_begin_before_input", "BEGIN { print NF, NR, \"[\" $0 \"]\" }"),
      c("end_dollar0_preserved_nf", "END { print NF, $1 }", "a b\nc d e\n"),
      c("dollar0_assign_in_end", "END { $0 = \"x y z\"; print NF, $2 }", "q\n"),
      c("field_assign_numeric_string_compare", "{ $2 = \"10\"; print ($2 == 10.0) }", "a b\n"),
      c("field_assign_computed_number_format", "{ $1 = 0.1 + 0.2; print }", "x\n"),
      c("field_assign_big", "{ $1 = 1e20; $2 = 100000 * 100000; print }", "x y\n"),
      c("record_with_crlf", "{ print length($0), $NF }", "ab cd\r\nef\r\n"),
      c("record_only_separators", "{ print NF }", "   \n\t\n"),
      c("record_leading_trailing_ws", "{ print NF, \"[\" $1 \"]\" }", "  a b  \n"),
      c("empty_lines_count", "END { print NR }", "\n\n\n"),
      c("no_trailing_newline_end_nr", "END { print NR, $0 }", "a\nb"),
    ],
  )
  out
}

# Third pass: diagnostics for declarations, newlines, and regexp constants.
pure third_pass() -> List[Case] {
  var out: List[Case] = []
  out += family(
    "diag",
    [
      c("declname_01", "function f(NR) {} BEGIN{}"),
      c("declname_02", "function NR() {} BEGIN{}"),
      c("declname_03", "function f(ENVIRON) {} BEGIN{}"),
      c("declname_04", "function ENVIRON() {} BEGIN{}"),
      c("declname_05", "function f(FUNCTAB) {} BEGIN{}"),
      c("declname_06", "function FUNCTAB() {} BEGIN{}"),
      c("declname_07", "function f(SYMTAB) {} BEGIN{}"),
      c("declname_08", "function SYMTAB() {} BEGIN{}"),
      c("declname_09", "function f(PROCINFO) {} BEGIN{}"),
      c("declname_10", "function PROCINFO() {} BEGIN{}"),
      c("declname_11", "function f(length) {} BEGIN{}"),
      c("declname_12", "function length() {} BEGIN{}"),
      c("declname_13", "function f(substr) {} BEGIN{}"),
      c("declname_14", "function substr() {} BEGIN{}"),
      c("declname_15", "function f(gensub) {} BEGIN{}"),
      c("declname_16", "function gensub() {} BEGIN{}"),
      c("declname_17", "function f(systime) {} BEGIN{}"),
      c("declname_18", "function systime() {} BEGIN{}"),
      c("declname_19", "function f(in) {} BEGIN{}"),
      c("declname_20", "function in() {} BEGIN{}"),
      c("declname_21", "function f(func) {} BEGIN{}"),
      c("declname_22", "function func() {} BEGIN{}"),
      c("declname_23", "function f(switch) {} BEGIN{}"),
      c("declname_24", "function switch() {} BEGIN{}"),
      c("declname_25", "function f(case) {} BEGIN{}"),
      c("declname_26", "function case() {} BEGIN{}"),
      c("declname_27", "function f(BEGINFILE) {} BEGIN{}"),
      c("declname_28", "function BEGINFILE() {} BEGIN{}"),
      c("declname_29", "function f(ENDFILE) {} BEGIN{}"),
      c("declname_30", "function ENDFILE() {} BEGIN{}"),
      c("declname_31", "function f(getline) {} BEGIN{}"),
      c("declname_32", "function getline() {} BEGIN{}"),
      c("newline_in_01", "function f(a) {return a} BEGIN { print f(1\n) }"),
      c("newline_in_02", "function f(a,b) {return a} BEGIN { print f(1\n,2) }"),
      c("newline_in_03", "function f(a,b) {return a} BEGIN { print f(\n1,2) }"),
      c("newline_in_04", "function f(a,b) {return a} BEGIN { print f(1,\n2) }"),
      c("newline_in_05", "BEGIN { print (1\n) }"),
      c("newline_in_06", "BEGIN { print (\n1) }"),
      c("newline_in_07", "BEGIN { x = (1\n) }"),
      c("newline_in_08", "BEGIN { x = (\n1) }"),
      c("newline_in_09", "BEGIN { a[1,\n2]; print length(a) }"),
      c("newline_in_10", "BEGIN { a[\n1]; print length(a) }"),
      c("newline_in_11", "BEGIN { print length(\n) }"),
      c("newline_in_12", "BEGIN { print substr(\"abc\",\n2) }"),
      c("newline_in_13", "BEGIN { print substr(\"abc\"\n,2) }"),
      c("newline_in_14", "BEGIN { print substr(\n\"abc\",2) }"),
      c("newline_in_15", "BEGIN { for (k in a\n) print k }"),
      c("newline_in_16", "BEGIN { for (\nk in a) print k }"),
      c("newline_in_17", "BEGIN { if (1\n) print 1 }"),
      c("newline_in_18", "BEGIN { while (\n0) print 1 }"),
      c("newline_in_19", "function f(a,\nb) { } BEGIN{}"),
      c("newline_in_20", "function f(a\n,b) { } BEGIN{}"),
      c("newline_in_21", "function f(\na,b) { } BEGIN{}"),
      c("newline_in_22", "function f(a,b\n) { } BEGIN{}"),
      c("newline_in_23", "BEGIN { print 1,\n2 }"),
      c("newline_in_24", "BEGIN { print 1\n,2 }"),
      c("newline_in_25", "BEGIN { x = 1 ?\n2 : 3 }"),
      c("newline_in_26", "BEGIN { x = 1 ? 2\n: 3 }"),
      c("newline_in_27", "BEGIN { x = 1 ? 2 :\n3 }"),
      c("newline_in_28", "BEGIN { x = 1 &&\n1 }"),
      c("newline_in_29", "BEGIN { x = 1 ||\n1 }"),
      c("newline_in_30", "BEGIN { x = 1\n&& 1 }"),
      c("newline_in_31", "BEGIN { x = 1 in\na }"),
      c("newline_in_32", "BEGIN { x = 1 ~\n2 }"),
      c("newline_in_33", "BEGIN { x = 1 ==\n2 }"),
      c("newline_in_34", "BEGIN { x = 1 |\ngetline }"),
      c("newline_in_35", "BEGIN { x = 1 +\n2 }"),
      c("newline_in_36", "BEGIN { x = 1 ;\n}"),
      c("newline_in_37", "BEGIN { x = 1 }\n;"),
      c("newline_in_38", "BEGIN { if (1) print 1;\nelse print 2 }"),
      c("newline_in_39", "BEGIN { if (1) print 1\nelse print 2 }"),
      c("newline_in_40", "BEGIN { if (1) { print 1 }\nelse print 2 }"),
      c("newline_in_41", "BEGIN { do print 1\nwhile (0) }"),
      c("newline_in_42", "BEGIN { do\nprint 1\nwhile (0) }"),
      c("newline_in_43", "BEGIN { do { print 1 }\nwhile (0) }"),
      c("newline_in_44", "BEGIN { do print 1; while (0) }"),
      c("newline_in_45", "BEGIN { for (i = 0;\ni < 2;\ni++) print i }"),
      c("newline_in_46", "BEGIN { for (i = 0\n; i < 2; i++) print i }"),
      c("newline_in_47", "BEGIN { for (i = 0; i < 2; i++)\nprint i }"),
      c("newline_in_48", "BEGIN { while (i < 2)\ni++; print i }"),
      c("newline_in_49", "BEGIN { { print 1 }\n}"),
      c("newline_in_50", "BEGIN { x[\"a\"\n] = 1 }"),
      c("newline_in_51", "BEGIN { print 1 > \n\"/dev/stdout\" }"),
      c("newline_in_52", "BEGIN { print 1 >\n\"/dev/stdout\" }"),
      c("newline_in_53", "BEGIN { print\n1 }"),
      c("newline_in_54", "BEGIN { return\n}"),
      c("rule_noaction_01", "BEGIN"),
      c("rule_noaction_02", "BEGIN\n"),
      c("rule_noaction_03", "BEGIN\n\n\n{x}"),
      c("rule_noaction_04", "END\n"),
      c("rule_noaction_05", "BEGIN # c\n{}"),
      c("rule_noaction_06", "x=1\nBEGIN\nBEGIN {}"),
      c("rule_noaction_07", "BEGIN;"),
      c("rule_noaction_08", "BEGIN;\n{x}"),
      c("rule_noaction_09", "BEGIN ;;\n{x}"),
      c("rule_noaction_10", "BEGIN\n# c\n\nEND"),
      c("rule_noaction_11", "x=1\nBEGIN\n"),
      c("rule_noaction_12", "BEGIN; END; BEGIN { print 1 }"),
      c("rule_noaction_13", "BEGIN END"),
      c("rule_noaction_14", "BEGIN,END\n"),
      c("rule_noaction_15", ";"),
      c("rule_noaction_16", ";\n{x}"),
      c("rule_noaction_17", ";\n\n;"),
      c("rule_noaction_18", "BEGIN { x }\n;"),
      c("rule_noaction_19", "BEGIN { x };"),
      c("rule_noaction_20", "BEGIN { print 1 };;\nEND { print 2 }"),
      c("rule_noaction_21", "{ print 1 } ;\n;"),
      c("regexconst_01", "function f(v) { return v } { print f(/b/) }"),
      c("regexconst_02", "function f(a, v) { return v } { print f(1, /b/), f(/a/, 2) }"),
      c("regexconst_03", "{ print length(/b/) }"),
      c("regexconst_04", "{ print substr(\"abc\", /b/) }"),
      c("regexconst_05", "{ print index(\"abc\", /b/) }"),
      c("regexconst_06", "{ x = split(\"abc\", a, /b/); print x }"),
      c("regexconst_07", "{ print match(\"abc\", /b/) }"),
      c("regexconst_08", "{ print toupper(/b/) }"),
      c("regexconst_09", "function f(v) { return v } { print f(!/b/), f((/b/)) }"),
      c("regexconst_10", "function f(v) { return v } { print f(/b/ ~ \"x\") }"),
      c("regexconst_11", "function f(v) { return v }\n{ print f(\n /b/) }"),
      c("regexconst_12", "BEGIN { print sprintf(\"%d\", /x/) }"),
      c("regexconst_13", "BEGIN { x = /a/ + 1 }"),
      c("regexconst_14", "BEGIN { print (/a/) }"),
      c("regexconst_15", "{ print index(\"abc\", /b/) }"),
      c("regexconst_16", "BEGIN { print index(\"abc\", /b/) }"),
      c("regexconst_17", "BEGIN { if (0) print index(\"abc\", /b/) }"),
      c("regexconst_18", "function f() { return index(\"abc\", /b/) } BEGIN { }"),
      c("regexconst_19", "BEGIN { print index(/b/, \"b\") }"),
      c("regexconst_20", "BEGIN { x = \"a\" ~ /a/ ~ \"b\" }"),
      c("regexconst_21", "BEGIN { print /a/ ~ \"1\" }"),
      c("regexconst_22", "BEGIN { print /a/ !~ \"1\" }"),
      c("regexconst_23", "BEGIN { print \"a\" ~ /a/ }"),
      c("regexconst_24", "BEGIN { print (/a/) ~ 1 }"),
      c("source_end_01", "BEGIN { print 1\n"),
      c("source_end_02", "BEGIN { print 1\n\n"),
      c("source_end_03", "BEGIN { print 1\n\nx"),
      c("source_end_04", "/x/,\n"),
      c("source_end_05", "/x/,"),
      c("source_end_06", "BEGIN { x = 1 +"),
      c("source_end_07", "BEGIN { x = 1 +\n"),
      c("source_end_08", "BEGIN {"),
      c("source_end_09", "BEGIN {\n"),
      c("source_end_10", "BEGIN { print 1,"),
      c("source_end_11", "BEGIN { print 1,\n"),
      c("source_end_12", "BEGIN { print (1"),
      c("source_end_13", "BEGIN { print (1\n"),
      c("source_end_14", "BEGIN { a["),
      c("source_end_15", "BEGIN { a[1"),
      c("source_end_16", "BEGIN { print 1 }\n{"),
      c("source_end_17", "BEGIN { print 1 }\n{\n"),
      c("source_end_18", "function f("),
      c("source_end_19", "function f(a"),
      c("source_end_20", "function f(a)"),
      c("source_end_21", "function f(a)\n"),
      c("source_end_22", "BEGIN { if (1"),
      c("source_end_23", "BEGIN { if (1)"),
      c("source_end_24", "BEGIN { if (1)\n"),
      c("source_end_25", "BEGIN { while (1)"),
      c("source_end_26", "BEGIN { do"),
      c("source_end_27", "BEGIN { do print 1"),
      c("source_end_28", "BEGIN { for (;;"),
      c("source_end_29", "BEGIN { x = "),
      c("source_end_30", "BEGIN { x = \n"),
      c("source_end_31", "BEGIN { print 1 >"),
      c("source_end_32", "BEGIN { print 1 > \n"),
      c("source_end_33", "BEGIN { getline <"),
      c("source_end_34", "BEGIN { x ? 1"),
      c("source_end_35", "BEGIN { x ? 1 :"),
      c("source_end_36", "BEGIN { x = 1 &&"),
      c("source_end_37", "BEGIN { x = 1 ||\n"),
      c("source_end_38", "BEGIN { print 1; "),
      c("source_end_39", "BEGIN { print 1;\n"),
      c("source_end_40", "BEGIN { print 1 }\nEND"),
      c("source_end_41", "/x/ ||"),
      c("source_end_42", "/x/ ||\n"),
      c("source_end_43", "x =="),
      c("source_end_44", "a = (1 +\n"),
      c("source_end_45", "("),
      c("source_end_46", "(\n"),
      c("source_end_47", "\n("),
      c("source_end_48", "# c\n("),
      c("source_end_49", "BEGIN { x = \"a\n\" }"),
      c("source_end_50", "BEGIN { x = /a\n/ }"),
      c("source_end_51", "BEGIN { x = \"abc"),
      c("source_end_52", "BEGIN { x = /abc"),
      c("source_end_53", "BEGIN { print 1 } }"),
      c("source_end_54", "BEGIN { print 1 } }\n"),
      c("source_end_55", "BEGIN { ) }"),
      c("source_end_56", "BEGIN { ) }\n"),
      c("source_end_57", "BEGIN { print @ }"),
      c("source_end_58", "1 +"),
      c("source_end_59", "1 +\n"),
      c("source_end_60", "1 +\n\n\n"),
      c("string_end_01", "BEGIN { x = \"a\n\" }"),
      c("string_end_02", "BEGIN { x = \"abc"),
      c("string_end_03", "BEGIN { x = \"abc\n"),
      c("string_end_04", "BEGIN { x = \"a\\\nb\"; print x }"),
      c("string_end_05", "BEGIN { print \"a\\"),
      c("string_end_06", "BEGIN {\n x = \"a\n}"),
      c("string_end_07", "x = \"a\\\""),
      c("string_end_08", "BEGIN { x ? 1"),
      c("string_end_09", "BEGIN { x ? 1 : 2 ?"),
      c("string_end_10", "BEGIN { x = 1 ? 2 : 3"),
      c("string_end_11", "BEGIN { x ?\n1 : 2 }"),
      c("string_end_12", "BEGIN { print \"a\" > \"/dev/stdout\n\"; }"),
    ],
  )
  out
}

# Fourth pass: typing, arithmetic, bit functions, regexp diagnostics and
# source positions of run-time failures.
pure fourth_pass() -> List[Case] {
  var out: List[Case] = []
  out += family(
    "typing",
    [
      c("01", "BEGIN { print length(a); a[1]; print length(a) }"),
      c("02", "BEGIN { a[1]; print length(a) }"),
      c("03", "BEGIN { print length(a); a = 3; print a }"),
      c("04", "function f(p) { return length(p) } BEGIN { print f(a); a[1]; print length(a) }"),
      c("05", "function f(p) { p[1] = 1 } BEGIN { print length(a); f(a) }"),
      c("06", "BEGIN { print length(a), typeof(a) }"),
      c("07", "BEGIN { print typeof(a); print length(a); print typeof(a) }"),
      c("08", "BEGIN { print length(a); print (1 in a) }"),
      c("09", "BEGIN { print length(a); delete a }"),
      c("10", "BEGIN { print length(a); split(\"x y\", a) }"),
      c("11", "BEGIN { print length(a); for (k in a) print k }\n"),
      c("12", "function f(p) { p = 1; p[1] = 2 } BEGIN { f() }"),
      c("13", "function f(p) { p = 1; return (1 in p) } BEGIN { f() }"),
      c("14", "function f(p) { p = 1; for (k in p) print k } BEGIN { f() }"),
      c("15", "function f(p) { p = 1; delete p } BEGIN { f() }"),
      c("16", "function f(p) { p = 1; split(\"a b\", p) } BEGIN { f() }"),
      c("17", "function f(p) { p[1] = 1 } BEGIN { a = 1; f(a) }"),
      c("18", "function f(p) { return p[1] } BEGIN { a = 1; f(a) }"),
      c("19", "function f(p) { return length(p) } BEGIN { a[1]; a[2]; print f(a) }"),
      c("20", "function f(p) { return (1 in p) } BEGIN { a = 5; print f(a) }"),
      c("21", "function f(p) { delete p } BEGIN { a = 5; f(a) }"),
      c("22", "function f(p) { return asort(p) } BEGIN { a = 5; print f(a) }"),
      c("23", "function f(p) { p = 1 } BEGIN { a[1]; f(a) }"),
      c("24", "function f(p) { return p + 0 } BEGIN { a[1]; print f(a) }"),
      c("25", "function f(p) { return p \"\" } BEGIN { a[1]; print f(a) }"),
      c("26", "function f(p) { print p } BEGIN { a[1]; f(a) }"),
      c("27", "BEGIN { a[1]; print a }"),
      c("28", "BEGIN { a[1]; a = 1 }"),
      c("29", "BEGIN { a[1]; print a + 1 }"),
      c("30", "BEGIN { a = 1; a[1] = 1 }"),
      c("31", "BEGIN { a = 1; print (1 in a) }"),
      c("32", "BEGIN { a = 1; for (k in a) print k }"),
      c("33", "BEGIN { a = 1; delete a }"),
      c("34", "BEGIN { a = 1; delete a[1] }"),
      c("35", "BEGIN { a = 1; n = split(\"a b\", a) }"),
      c("36", "BEGIN { a[1]; getline a < \"/dev/null\" }"),
      c("37", "BEGIN { a[1]; sub(/x/, \"y\", a) }"),
      c("38", "BEGIN { a[1]; n = split(\"a b\", a, a) }"),
      c("39", "BEGIN { a[1]; print length(a b) }"),
      c("40", "BEGIN { a[1]; b = a \"\" }"),
      c("41", "BEGIN { a[1]; printf \"%s\", a }"),
      c("42", "BEGIN { a[1]; print substr(a, 1) }\n"),
      c("43", "BEGIN { a = 1; b[1]; print asort(b, a) }"),
      c("44", "BEGIN { a = 1; print asort(a) }"),
      c("45", "BEGIN { a = 1; print asorti(a) }"),
      c("46", "function f(p, q) { q = 1; p[1] } BEGIN { f(a, b); print \"ok\" }"),
      c("47", "function f(p) { p[1] = 1; p = 2 } BEGIN { f(a) }"),
      c("48", "function g(q) { q = 1 } function f(p) { g(p) } BEGIN { a[1]; f(a) }"),
      c("49", "BEGIN { print typeof(x) }"),
      c("50", "BEGIN { x = y; print typeof(x), typeof(y) }"),
      c("51", "BEGIN { a[1]; print typeof(a[1]) }"),
      c("52", "BEGIN { print typeof(a[1]); print typeof(a[1]) }"),
      c("53", "BEGIN { a[1] = x; print typeof(a[1]) }"),
      c("54", "BEGIN { x = \"\"; print typeof(x) }"),
      c("55", "BEGIN { print typeof($5) }"),
      c("56", "{ print typeof($5), typeof($1), typeof($0) }"),
      c("57", "BEGIN { x[1]; print typeof(x) }"),
      c("58", "BEGIN { print typeof(1 + 1), typeof(\"a\" 1), typeof(1 == 1) }"),
      c("59", "function f(p) { return typeof(p) } BEGIN { print f(), f(1), f(\"a\"), f(z) }"),
      c("60", "function f(p) { return typeof(p) } BEGIN { a[1]; print f(a) }"),
      c("61", "BEGIN { n = split(\"1 b\", a); print typeof(a[1]), typeof(a[2]) }"),
      c("62", "BEGIN { x = \"3x\" + 0; print typeof(x) }"),
      c("63", "BEGIN { print typeof(ENVIRON), typeof(ARGV), typeof(NR), typeof(FS), typeof(NF), typeof(RSTART) }"),
      c("64", "BEGIN { print typeof(a), isarray(a); a[1]; print typeof(a), isarray(a) }"),
      c("65", "BEGIN { print length(x), typeof(x) }"),
      c("66", "BEGIN { x = x; print typeof(x) }"),
      c("67", "BEGIN { x += 0; print typeof(x) }"),
      c("68", "BEGIN { \"echo 5\" | getline v; print typeof(v) }"),
      c(
        "69",
        "BEGIN { print typeof(substr(\"a\", 1)), typeof(length(\"a\")), typeof(sprintf(\"%d\", 1)), typeof(strtonum(\"1\")) }",
      ),
      c("70", "BEGIN { print typeof(-x), typeof(!x), typeof(x \"\"), typeof(x + 0) }"),
      c("71", "BEGIN { x = y; y[1] = 1; print \"ok\" }"),
      c("72", "BEGIN { print y; y[1] = 1; print \"ok\" }"),
      c("73", "BEGIN { if (y == 0) print \"z\"; y[1] = 1; print \"ok\" }"),
      c("74", "BEGIN { print length(y); y[1] = 1; print \"ok\" }"),
      c("75", "BEGIN { y[1] = 1; x = y; print \"ok\" }"),
      c("76", "function f(p) { return p } BEGIN { f(y); y[1] = 1; print \"ok\" }"),
      c("77", "function f(p) { p[1] = 1 } BEGIN { f(y); print length(y), \"ok\" }"),
      c("78", "function f(p) { return p + 0 } BEGIN { f(y); y[1] = 1; print \"ok\" }"),
      c("79", "BEGIN { z = (y == 1); print typeof(y) }"),
      c("80", "BEGIN { print typeof(y); print typeof(y) }"),
      c("81", "BEGIN { print y \"\"; print typeof(y) }"),
      c("82", "BEGIN { y++; print typeof(y) }"),
      c("83", "BEGIN { print (1 in y); print typeof(y) }"),
      c("84", "BEGIN { for (k in y) ; print typeof(y) }"),
      c("85", "BEGIN { printf \"%s\", y; print typeof(y) }"),
      c("86", "BEGIN { x[y] = 1; print typeof(y) }"),
      c("87", "BEGIN { if (y) print 1; print typeof(y) }"),
      c("88", "BEGIN { while (y) ; print typeof(y) }"),
      c("89", "BEGIN { $0 = y; print typeof(y) }"),
      c("90", "BEGIN { print -y; print typeof(y) }"),
    ],
  )
  out += family(
    "arith",
    [
      c("01", "BEGIN { x = 1 / 0 }"),
      c("02", "BEGIN { x = 1 % 0 }"),
      c("03", "BEGIN { print 1 / 0 }"),
      c("04", "BEGIN { y = 0; print 1 / y }"),
      c("05", "BEGIN { print x / 0 }"),
      c("06", "BEGIN { print 1 / (0) }"),
      c("07", "BEGIN { print 1 / 0.0 }"),
      c("08", "BEGIN { print 1 / \"0\" }"),
      c("09", "BEGIN { print 1 / -0 }"),
      c("10", "BEGIN { print 1 / (1 - 1) }"),
      c("11", "BEGIN { x /= 0 }"),
      c("12", "BEGIN { x = 5; x /= 0 }"),
      c("13", "BEGIN { x %= 0 }"),
      c("14", "BEGIN { print 0 / 0 }"),
      c("15", "BEGIN { print 1 / 0 > \"/dev/null\" }"),
      c("16", "BEGIN { if (0) print 1 / 0 }"),
      c("17", "function f() { return 1 / 0 } BEGIN { }"),
      c("18", "BEGIN { print 1 / 00 }"),
      c("19", "BEGIN { print 1 / 0e5 }"),
      c("20", "BEGIN { print 1 / 0x0 }"),
      c("21", "BEGIN { print 2 / 1 / 0 }"),
      c("22", "BEGIN { print 5 % 0 }"),
      c("23", "BEGIN { print -1 / 0 }"),
      c("24", "BEGIN { print (1) / (0) }"),
      c("25", "BEGIN { print 1 /0 }"),
      c("26", "BEGIN { print 1/0 }"),
      c("27", "BEGIN { print 1 / 0 ; print \"after\" }\n"),
      c("28", "{ print $1 / 0 }"),
      c("29", "BEGIN { print x % 0 }"),
      c("30", "BEGIN { x = 3; x %= 0 }"),
      c("31", "BEGIN { x /= 0 }"),
      c("32", "BEGIN { print 1 / (0) }"),
      c("33", "BEGIN { print 4 / 2 * 0 }"),
      c("34", "BEGIN { print 1 / 2 / 0 }"),
      c("35", "BEGIN { print 1 / -0 }"),
      c("36", "BEGIN { print 1 / +0 }"),
      c("37", "BEGIN { print 1 / !1 }"),
      c("38", "BEGIN { print 1 / (2 - 2) }"),
      c("39", "BEGIN { print 1 / 2 - 2 }"),
      c("40", "BEGIN { print 8 / 0 ^ 1 }"),
      c("41", "BEGIN { print 8 / 0 ^ 0 }"),
      c("42", "BEGIN { print 1 / \"\" }"),
      c("43", "BEGIN { print 1 / 0 \"x\" }"),
      c("44", "BEGIN { print length(1 / 0) }"),
      c("45", "BEGIN { a[1 / 0] = 1 }"),
      c("46", "BEGIN { for (i = 0; i <= 33; i++) printf \"%d \", compl(i); print \"\" }"),
      c(
        "47",
        "BEGIN { for (e = 1; e < 64; e += 3) printf \"%d \", compl(2^e); print \"\"; for (e = 1; e < 64; e += 5) printf \"%d \", compl(2^e - 1); print \"\" }",
      ),
      c("48", "BEGIN { print compl(1e18), compl(2^63), compl(2^64), compl(1e30) }"),
      c("49", "BEGIN { print compl(-1) }"),
      c("50", "BEGIN { print compl(\"x\"), compl(\"\") }"),
      c("51", "BEGIN { print compl(12.9), compl(0.999) }\n"),
      c("52", "BEGIN { print lshift(-1, 1) }"),
      c("53", "BEGIN { print rshift(1, -2) }"),
      c("54", "BEGIN { print lshift(2.5, 1.5), lshift(1, 64), lshift(1, 70), rshift(1, 64), rshift(2^40, 3) }"),
      c(
        "55",
        "BEGIN { print lshift(2^53, 1), lshift(1, 53), lshift(1, 60), lshift(1, 63), lshift(3, 63), lshift(2^63, 1) }",
      ),
      c("56", "BEGIN { print rshift(2^63, 1), rshift(2^64 - 2048, 60), rshift(1e30, 1) }"),
      c("57", "BEGIN { print lshift(1e30, 1), lshift(2^64, 0), and(2^64, 1), or(2^64, 1) }"),
      c("58", "BEGIN { print and(2^53, 2^53 + 2), or(2^60, 1), xor(2^62, 2^62), and(1e18, 2^62) }"),
      c("59", "BEGIN { print and(1, 2^64 - 2048), and(2^64, 2^64) }"),
      c(
        "60",
        "BEGIN { print strtonum(\"0x\"), strtonum(\"0xg\"), strtonum(\"-0x10\"), strtonum(\"0b11\"), strtonum(\" 12\"), strtonum(\"1e\"), strtonum(\"08\"), strtonum(\"1_000\") }",
      ),
      c("61", "BEGIN { print gensub(/a/, \"b\", \"x\", \"aaa\") }"),
      c("62", "BEGIN { print gensub(/a/, \"b\", 0, \"aaa\") }"),
      c("63", "BEGIN { print gensub(/a/, \"b\", -2, \"aaa\") }"),
      c("64", "BEGIN { print gensub(/a/, \"b\", 1.5, \"aaa\") }"),
      c("65", "BEGIN { print gensub(/a/, \"b\", \"G\", \"aaa\") }"),
      c("66", "BEGIN { print mktime(\"2020 01 02 03 04 05\", 1) }"),
      c("69", "BEGIN { print close(\"x\", \"sideways\") }"),
      c("70", "BEGIN { print close(\"x\", \"TO\") }"),
      c("71", "BEGIN { print close(\"x\", \"from\") }"),
      c("72", "BEGIN { n = patsplit(\"abc\", a, \"\"); print n }"),
      c("73", "BEGIN { n = patsplit(\"abc\", a, \"b\"); print n }"),
      c("74", "BEGIN { n = patsplit(\"a b\", a, \"[a-z]\", s); print n, s[0], s[1] }"),
      c("75", "BEGIN { print strftime(\"%Y\", 0, 1) }"),
      c("77", "BEGIN { print systime() > 0 }"),
      c("78", "BEGIN { print typeof(1, 2) }"),
      c("79", "BEGIN { print typeof(a) typeof(1) typeof(\"a\") typeof(a[1]) }"),
      c("80", "BEGIN { a[1]; print typeof(a), isarray(a), isarray(1) }"),
      c(
        "81",
        "BEGIN { print compl(5), lshift(1, 4), rshift(256, 4), and(7, 3), or(4, 1), xor(5, 1), strtonum(\"0x1F\"), strtonum(\"017\"), strtonum(\"1e2\") }",
      ),
      c("82", "BEGIN { print and(1.5, 3), or(-1, 1) }"),
    ],
  )
  out += family(
    "assign",
    [
      c("01", "BEGIN { x++ = 1 }"),
      c("02", "BEGIN { $x++ = 1 }"),
      c("03", "BEGIN { $1++ += 2 }"),
      c("04", "BEGIN { x++ ++ }"),
      c("05", "BEGIN { 1 = 2 }"),
      c("06", "BEGIN { \"a\" = 2 }"),
      c("07", "BEGIN { f() = 1 }"),
      c("08", "BEGIN { (x) = 1 }"),
      c("09", "BEGIN { x + 1 = 2 }"),
      c("10", "BEGIN { -x = 2 }"),
      c("11", "BEGIN { !x = 2 }"),
      c("12", "BEGIN { x = y = 2 + z = 3 }"),
      c("13", "BEGIN { x++ += 1 }"),
      c("14", "BEGIN { ++x = 1 }"),
      c("15", "BEGIN { ++x++ }"),
      c("16", "BEGIN { ++1 }"),
      c("17", "BEGIN { 1++ }"),
      c("18", "BEGIN { x ~ y = 1 }"),
      c("19", "BEGIN { (x, y) = 1 }"),
      c("20", "BEGIN { length = 1 }"),
      c("21", "BEGIN { length() = 1 }"),
      c("22", "BEGIN { a[1]++ = 1 }"),
      c("23", "BEGIN { getline = 1 }"),
      c("24", "BEGIN { $ = 1 }"),
      c("25", "BEGIN { x = }"),
      c("26", "BEGIN { = 1 }"),
      c("27", "BEGIN { x += }"),
      c("28", "BEGIN { x ^= 2; x **= 2; x ^ = 2 }"),
      c("29", "BEGIN { x = 1 += 2 }"),
    ],
  )
  out += family(
    "field_assign",
    [
      c("01", "{ i = 1; $++i = \"q\"; print i, $0 }", "3 4 5\n"),
      c("02", "{ i = 1; $i++ = \"q\"; print i, $0 }", "3 4 5\n"),
      c("03", "{ i = 0; ++$i; print $0 }", "3 4 5\n"),
      c("04", "{ i = 1; $--i = \"x\"; print $0 }", "3 4 5\n"),
      c("05", "{ $NF = \"z\"; print }", "3 4 5\n"),
      c("06", "{ $(NF) = \"z\"; print }", "3 4 5\n"),
      c("07", "{ x = 2; y = $x = \"w\"; print y, $0 }", "3 4 5\n"),
      c("08", "{ x = 1; $x = $x + 1; print }", "3 4 5\n"),
      c("09", "{ $NF = $NF * 2; print }", "3 4 5\n"),
      c("10", "{ print $NF = 7, $0 }", "3 4 5\n"),
      c("11", "{ a[1] = 2; $a[1] = \"k\"; print }", "3 4 5\n"),
      c("12", "{ $a = 1; print }", "3 4 5\n"),
      c("13", "{ $x = 1; print NF }", "3 4 5\n"),
      c("14", "{ x = 3; $x = \"c\"; print NF, $0 }", "3 4 5\n"),
      c("15", "{ n = 1; $n++; print; print n }", "3 4 5\n"),
      c("16", "{ n = 1; ++$n; print }", "3 4 5\n"),
      c("17", "{ n = 2; $n--; print }", "3 4 5\n"),
      c("18", "{ print -$1, !$1, $1^2, $1 $2 }", "3 4 5\n"),
      c("19", "{ print $1++ + ++$2, $1, $2 }", "3 4 5\n"),
      c("20", "{ $1 = \"a\"; $2 = \"b\" ; print NF }", "3 4 5\n"),
      c("21", "{ print $$1 }", "3 4 5\n"),
      c("22", "{ $$1 = \"x\"; print }", "3 4 5\n"),
      c("23", "{ print $(1)(2) }", "3 4 5\n"),
      c("24", "{ print $1$2 }", "3 4 5\n"),
      c("25", "{ print $-0 }", "3 4 5\n"),
      c("26", "{ print $+1 }", "3 4 5\n"),
      c("27", "{ print $!1 }", "3 4 5\n"),
      c("28", "{ print $1.5 }", "3 4 5\n"),
    ],
  )
  out += family(
    "arity",
    [
      c("01", "BEGIN { x = length(a0, a1) }"),
      c("02", "BEGIN { x = substr(a0) }"),
      c("03", "BEGIN { x = substr(a0, a1, a2, a3) }"),
      c("04", "BEGIN { x = index(a0) }"),
      c("05", "BEGIN { x = index(a0, a1, a2) }"),
      c("06", "BEGIN { x = split(a0) }"),
      c("07", "BEGIN { x = split(a0, a1, a2, a3, a4) }"),
      c("08", "BEGIN { x = sub(a0) }"),
      c("09", "BEGIN { x = sub(a0, a1, a2, a3) }"),
      c("10", "BEGIN { x = gsub(a0) }"),
      c("11", "BEGIN { x = gsub(a0, a1, a2, a3) }"),
      c("12", "BEGIN { x = match(a0) }"),
      c("13", "BEGIN { x = match(a0, a1, a2, a3) }"),
      c("14", "BEGIN { x = sin() }"),
      c("15", "BEGIN { x = sin(a0, a1) }"),
      c("16", "BEGIN { x = cos() }"),
      c("17", "BEGIN { x = cos(a0, a1) }"),
      c("18", "BEGIN { x = atan2(a0) }"),
      c("19", "BEGIN { x = atan2(a0, a1, a2) }"),
      c("20", "BEGIN { x = exp() }"),
      c("21", "BEGIN { x = exp(a0, a1) }"),
      c("22", "BEGIN { x = log() }"),
      c("23", "BEGIN { x = log(a0, a1) }"),
      c("24", "BEGIN { x = sqrt() }"),
      c("25", "BEGIN { x = sqrt(a0, a1) }"),
      c("26", "BEGIN { x = int() }"),
      c("27", "BEGIN { x = int(a0, a1) }"),
      c("28", "BEGIN { x = rand(a0) }"),
      c("29", "BEGIN { x = srand(a0, a1) }"),
      c("30", "BEGIN { x = tolower() }"),
      c("31", "BEGIN { x = tolower(a0, a1) }"),
      c("32", "BEGIN { x = toupper() }"),
      c("33", "BEGIN { x = toupper(a0, a1) }"),
      c("34", "BEGIN { x = system() }"),
      c("35", "BEGIN { x = system(a0, a1) }"),
      c("36", "BEGIN { x = close() }"),
      c("37", "BEGIN { x = close(a0, a1, a2) }"),
      c("38", "BEGIN { x = fflush(a0, a1) }"),
      c("39", "BEGIN { x = lshift(a0) }"),
      c("40", "BEGIN { x = lshift(a0, a1, a2) }"),
      c("41", "BEGIN { x = rshift(a0) }"),
      c("42", "BEGIN { x = rshift(a0, a1, a2) }"),
      c("43", "BEGIN { x = compl() }"),
      c("44", "BEGIN { x = compl(a0, a1) }"),
      c("45", "BEGIN { x = strtonum() }"),
      c("46", "BEGIN { x = strtonum(a0, a1) }"),
      c("47", "BEGIN { x = systime(a0) }"),
      c("48", "BEGIN { x = strftime(a0, a1, a2, a3) }"),
      c("49", "BEGIN { x = mktime() }"),
      c("50", "BEGIN { x = mktime(a0, a1, a2) }"),
      c("51", "BEGIN { x = gensub(a0, a1) }"),
      c("52", "BEGIN { x = gensub(a0, a1, a2, a3, a4) }"),
      c("53", "BEGIN { x = asort() }"),
      c("54", "BEGIN { x = asort(a0, a1, a2, a3) }"),
      c("55", "BEGIN { x = asorti() }"),
      c("56", "BEGIN { x = asorti(a0, a1, a2, a3) }"),
      c("57", "BEGIN { x = patsplit(a0) }"),
      c("58", "BEGIN { x = patsplit(a0, a1, a2, a3, a4) }"),
      c("59", "BEGIN { x = typeof() }"),
      c("60", "BEGIN { x = typeof(a0, a1, a2) }"),
      c("61", "BEGIN { x = isarray() }"),
      c("62", "BEGIN { x = isarray(a0, a1) }"),
      c("63", "BEGIN { x = sprintf() }"),
      c("64", "BEGIN { x = and() }"),
      c("65", "BEGIN { x = and(1) }"),
      c("66", "BEGIN { x = or(1) }"),
      c("67", "BEGIN { x = xor() }"),
      c("68", "BEGIN { x = xor(1,2,3) }"),
      c("69", "BEGIN { x = sprintf(\"%d\") }"),
    ],
  )
  out += family(
    "regexp_syntax",
    [
      c("01", "BEGIN { r = \"[\"; print match(\"xaay\", r) }"),
      c("02", "BEGIN { print match(\"xaay\", /[/) }"),
      c("03", "BEGIN { r = \"[a\"; print match(\"xaay\", r) }"),
      c("04", "BEGIN { print match(\"xaay\", /[a/) }"),
      c("05", "BEGIN { r = \"[[:alpha:]\"; print match(\"xaay\", r) }"),
      c("06", "BEGIN { print match(\"xaay\", /[[:alpha:]/) }"),
      c("07", "BEGIN { r = \"[[:alpha:\"; print match(\"xaay\", r) }"),
      c("08", "BEGIN { print match(\"xaay\", /[[:alpha:/) }"),
      c("09", "BEGIN { r = \"[[:foo:]]\"; print match(\"xaay\", r) }"),
      c("10", "BEGIN { print match(\"xaay\", /[[:foo:]]/) }"),
      c("11", "BEGIN { r = \"[a-\"; print match(\"xaay\", r) }"),
      c("12", "BEGIN { print match(\"xaay\", /[a-/) }"),
      c("13", "BEGIN { r = \"[z-a]\"; print match(\"xaay\", r) }"),
      c("14", "BEGIN { print match(\"xaay\", /[z-a]/) }"),
      c("15", "BEGIN { r = \"[[.a.]]\"; print match(\"xaay\", r) }"),
      c("16", "BEGIN { print match(\"xaay\", /[[.a.]]/) }"),
      c("17", "BEGIN { r = \"[[=a=]]\"; print match(\"xaay\", r) }"),
      c("18", "BEGIN { print match(\"xaay\", /[[=a=]]/) }"),
      c("19", "BEGIN { r = \"[[.\"; print match(\"xaay\", r) }"),
      c("20", "BEGIN { print match(\"xaay\", /[[./) }"),
      c("21", "BEGIN { r = \"(\"; print match(\"xaay\", r) }"),
      c("22", "BEGIN { print match(\"xaay\", /(/) }"),
      c("23", "BEGIN { r = \")\"; print match(\"xaay\", r) }"),
      c("24", "BEGIN { print match(\"xaay\", /)/) }"),
      c("25", "BEGIN { r = \"(a\"; print match(\"xaay\", r) }"),
      c("26", "BEGIN { print match(\"xaay\", /(a/) }"),
      c("27", "BEGIN { r = \"a)\"; print match(\"xaay\", r) }"),
      c("28", "BEGIN { print match(\"xaay\", /a)/) }"),
      c("29", "BEGIN { r = \"*\"; print match(\"xaay\", r) }"),
      c("30", "BEGIN { print match(\"xaay\", /*/) }"),
      c("31", "BEGIN { r = \"+\"; print match(\"xaay\", r) }"),
      c("32", "BEGIN { print match(\"xaay\", /+/) }"),
      c("33", "BEGIN { r = \"?\"; print match(\"xaay\", r) }"),
      c("34", "BEGIN { print match(\"xaay\", /?/) }"),
      c("35", "BEGIN { r = \"a**\"; print match(\"xaay\", r) }"),
      c("36", "BEGIN { print match(\"xaay\", /a**/) }"),
      c("37", "BEGIN { r = \"a+*\"; print match(\"xaay\", r) }"),
      c("38", "BEGIN { print match(\"xaay\", /a+*/) }"),
      c("39", "BEGIN { r = \"{\"; print match(\"xaay\", r) }"),
      c("40", "BEGIN { print match(\"xaay\", /{/) }"),
      c("41", "BEGIN { r = \"a{\"; print match(\"xaay\", r) }"),
      c("42", "BEGIN { print match(\"xaay\", /a{/) }"),
      c("43", "BEGIN { r = \"a{1\"; print match(\"xaay\", r) }"),
      c("44", "BEGIN { print match(\"xaay\", /a{1/) }"),
      c("45", "BEGIN { r = \"a{1,\"; print match(\"xaay\", r) }"),
      c("46", "BEGIN { print match(\"xaay\", /a{1,/) }"),
      c("47", "BEGIN { r = \"a{1,2\"; print match(\"xaay\", r) }"),
      c("48", "BEGIN { print match(\"xaay\", /a{1,2/) }"),
      c("49", "BEGIN { r = \"a{,2}\"; print match(\"xaay\", r) }"),
      c("50", "BEGIN { print match(\"xaay\", /a{,2}/) }"),
      c("51", "BEGIN { r = \"a{2,1}\"; print match(\"xaay\", r) }"),
      c("52", "BEGIN { print match(\"xaay\", /a{2,1}/) }"),
      c("53", "BEGIN { r = \"a{99999}\"; print match(\"xaay\", r) }"),
      c("54", "BEGIN { print match(\"xaay\", /a{99999}/) }"),
      c("55", "BEGIN { r = \"a{1}{2}\"; print match(\"xaay\", r) }"),
      c("56", "BEGIN { print match(\"xaay\", /a{1}{2}/) }"),
      c("57", r"""BEGIN { r = "\\"; print match("xaay", r) }"""),
      c("58", r"""BEGIN { print match("xaay", /\/) }"""),
      c("59", r"""BEGIN { r = "a\\"; print match("xaay", r) }"""),
      c("60", r"""BEGIN { print match("xaay", /a\/) }"""),
      c("61", "BEGIN { r = \"()\"; print match(\"xaay\", r) }"),
      c("62", "BEGIN { print match(\"xaay\", /()/) }"),
      c("63", "BEGIN { r = \"(|a)\"; print match(\"xaay\", r) }"),
      c("64", "BEGIN { print match(\"xaay\", /(|a)/) }"),
      c("65", "BEGIN { r = \"a||b\"; print match(\"xaay\", r) }"),
      c("66", "BEGIN { print match(\"xaay\", /a||b/) }"),
      c("67", "BEGIN { r = \"|a\"; print match(\"xaay\", r) }"),
      c("68", "BEGIN { print match(\"xaay\", /|a/) }"),
      c("69", "BEGIN { r = \"a|\"; print match(\"xaay\", r) }"),
      c("70", "BEGIN { print match(\"xaay\", /a|/) }"),
      c("71", "BEGIN { r = \"^*\"; print match(\"xaay\", r) }"),
      c("72", "BEGIN { print match(\"xaay\", /^*/) }"),
      c("73", "BEGIN { r = \"$*\"; print match(\"xaay\", r) }"),
      c("74", "BEGIN { print match(\"xaay\", /$*/) }"),
      c("75", "BEGIN { r = \"a^b\"; print match(\"xaay\", r) }"),
      c("76", "BEGIN { print match(\"xaay\", /a^b/) }"),
      c("77", "BEGIN { r = \"a$b\"; print match(\"xaay\", r) }"),
      c("78", "BEGIN { print match(\"xaay\", /a$b/) }"),
      c("79", "BEGIN { r = \"(*a)\"; print match(\"xaay\", r) }"),
      c("80", "BEGIN { print match(\"xaay\", /(*a)/) }"),
      c("81", "BEGIN { r = \"a(*)\"; print match(\"xaay\", r) }"),
      c("82", "BEGIN { print match(\"xaay\", /a(*)/) }"),
      c("83", r"""BEGIN { r = "\\("; print match("xaay", r) }"""),
      c("84", r"""BEGIN { print match("xaay", /\(/) }"""),
      c("85", r"""BEGIN { r = "\\)"; print match("xaay", r) }"""),
      c("86", r"""BEGIN { print match("xaay", /\)/) }"""),
      c("87", "BEGIN { r = \"[]\"; print match(\"xaay\", r) }"),
      c("88", "BEGIN { print match(\"xaay\", /[]/) }"),
      c("89", "BEGIN { r = \"[^]\"; print match(\"xaay\", r) }"),
      c("90", "BEGIN { print match(\"xaay\", /[^]/) }"),
      c("91", "BEGIN { r = \"[]a]\"; print match(\"xaay\", r) }"),
      c("92", "BEGIN { print match(\"xaay\", /[]a]/) }"),
      c("93", "BEGIN { r = \"[^]a]\"; print match(\"xaay\", r) }"),
      c("94", "BEGIN { print match(\"xaay\", /[^]a]/) }"),
      c("95", "BEGIN { r = \"[a-a]\"; print match(\"xaay\", r) }"),
      c("96", "BEGIN { print match(\"xaay\", /[a-a]/) }"),
      c("97", "BEGIN { r = \"[a-]\"; print match(\"xaay\", r) }"),
      c("98", "BEGIN { print match(\"xaay\", /[a-]/) }"),
      c("99", "BEGIN { r = \"[-a]\"; print match(\"xaay\", r) }"),
      c("100", "BEGIN { print match(\"xaay\", /[-a]/) }"),
      c("101", r"""BEGIN { r = "[\\]"; print match("xaay", r) }"""),
      c("102", r"""BEGIN { print match("xaay", /[\]/) }"""),
      c("103", r"""BEGIN { r = "[\\a]"; print match("xaay", r) }"""),
      c("104", r"""BEGIN { print match("xaay", /[\a]/) }"""),
      c("105", "BEGIN { r = \"(?:a)\"; print match(\"xaay\", r) }"),
      c("106", "BEGIN { print match(\"xaay\", /(?:a)/) }"),
      c("107", r"""BEGIN { r = "\\<"; print match("xaay", r) }"""),
      c("108", r"""BEGIN { print match("xaay", /\</) }"""),
      c("109", r"""BEGIN { r = "\\>"; print match("xaay", r) }"""),
      c("110", r"""BEGIN { print match("xaay", /\>/) }"""),
      c("111", r"""BEGIN { r = "\\y"; print match("xaay", r) }"""),
      c("112", r"""BEGIN { print match("xaay", /\y/) }"""),
      c("113", r"""BEGIN { r = "\\B"; print match("xaay", r) }"""),
      c("114", r"""BEGIN { print match("xaay", /\B/) }"""),
      c("115", r"""BEGIN { r = "\\w"; print match("xaay", r) }"""),
      c("116", r"""BEGIN { print match("xaay", /\w/) }"""),
      c("117", r"""BEGIN { r = "\\W"; print match("xaay", r) }"""),
      c("118", r"""BEGIN { print match("xaay", /\W/) }"""),
      c("119", r"""BEGIN { r = "\\s"; print match("xaay", r) }"""),
      c("120", r"""BEGIN { print match("xaay", /\s/) }"""),
      c("121", r"""BEGIN { r = "\\S"; print match("xaay", r) }"""),
      c("122", r"""BEGIN { print match("xaay", /\S/) }"""),
      c("123", r"""BEGIN { r = "\\`"; print match("xaay", r) }"""),
      c("124", r"""BEGIN { print match("xaay", /\`/) }"""),
      c("125", r"""BEGIN { r = "\\'"; print match("xaay", r) }"""),
      c("126", r"""BEGIN { print match("xaay", /\'/) }"""),
      c("127", r"""BEGIN { r = "\\1"; print match("xaay", r) }"""),
      c("128", r"""BEGIN { print match("xaay", /\1/) }"""),
      c("129", r"""BEGIN { r = "(a)\\1"; print match("xaay", r) }"""),
      c("130", r"""BEGIN { print match("xaay", /(a)\1/) }"""),
      c("131", "BEGIN { r = \"a{0}\"; print match(\"xaay\", r) }"),
      c("132", "BEGIN { print match(\"xaay\", /a{0}/) }"),
      c("133", "BEGIN { r = \"a{0,0}\"; print match(\"xaay\", r) }"),
      c("134", "BEGIN { print match(\"xaay\", /a{0,0}/) }"),
      c("135", "BEGIN { r = \"a{1,}\"; print match(\"xaay\", r) }"),
      c("136", "BEGIN { print match(\"xaay\", /a{1,}/) }"),
      c("137", "BEGIN { r = \"x{-1}\"; print match(\"xaay\", r) }"),
      c("138", "BEGIN { print match(\"xaay\", /x{-1}/) }"),
      c("139", "BEGIN { r = \"[[:alpha:][:digit:]]\"; print match(\"xaay\", r) }"),
      c("140", "BEGIN { print match(\"xaay\", /[[:alpha:][:digit:]]/) }"),
      c("141", "BEGIN { r = \"[[:^alpha:]]\"; print match(\"xaay\", r) }"),
      c("142", "BEGIN { print match(\"xaay\", /[[:^alpha:]]/) }"),
      c("143", "BEGIN { r = \"[:alpha:]\"; print match(\"xaay\", r) }"),
      c("144", "BEGIN { print match(\"xaay\", /[:alpha:]/) }"),
      c("145", "BEGIN { r = \"[[:alpha]]\"; print match(\"xaay\", r) }"),
      c("146", "BEGIN { print match(\"xaay\", /[[:alpha]]/) }"),
      c("147", "BEGIN { r = \"[a-z-9]\"; print match(\"xaay\", r) }"),
      c("148", "BEGIN { print match(\"xaay\", /[a-z-9]/) }"),
      c("149", "BEGIN { r = \"[--/]\"; print match(\"xaay\", r) }"),
      c("150", "BEGIN { r = \"[%--]\"; print match(\"xaay\", r) }"),
      c("151", "BEGIN { print match(\"xaay\", /[%--]/) }"),
      c("152", r"""BEGIN { r = "\\."; print match("xaay", r) }"""),
      c("153", r"""BEGIN { print match("xaay", /\./) }"""),
      c("154", r"""BEGIN { r = "\\/"; print match("xaay", r) }"""),
      c("155", r"""BEGIN { r = "a\\{2\\}"; print match("xaay", r) }"""),
      c("156", r"""BEGIN { print match("xaay", /a\{2\}/) }"""),
      c("157", r"""BEGIN { r = "\\{"; print match("xaay", r) }"""),
      c("158", r"""BEGIN { print match("xaay", /\{/) }"""),
      c("159", r"""BEGIN { r = "\\}"; print match("xaay", r) }"""),
      c("160", r"""BEGIN { print match("xaay", /\}/) }"""),
      c("161", r"""BEGIN { print match("a[", /a\[/), match("a)", /a\)/), match("a", /a|/), match("ab", /(a|)b/) }"""),
      c("162", "BEGIN { print \"x\" ~ /(/ }"),
      c("163", "BEGIN { print \"a\" ~ /a{1/ , \"a{1\" ~ /a{1/, \"a{\" ~ /a{/ }"),
      c("164", r"""BEGIN { print "a" ~ "a\\{" }"""),
      c("165", r"""BEGIN { print match("abcabc", /\`abc/), match("abcabc", /abc\'/), RSTART }"""),
      c("166", r"""BEGIN { print gsub(/\`/, "X", s), s }"""),
      c("167", r"""BEGIN { s = "a b"; print gsub(/\'/, "X", s), s }"""),
      c("168", r"""BEGIN { s = "aXb"; print gsub(/\`a|b\'/, "_", s), s }"""),
      c("169", r"""BEGIN { print match("a$b", /a\$b/), match("a$", /a$/), match("a$b", /$b/), match("ab", /a$|b/) }"""),
      c("170", "BEGIN { print match(\"x*\", /$*/), match(\"a\", /a$*/), match(\"a\", /^*/), match(\"*\", /^*/) }"),
      c("171", r"""BEGIN { print match("a+b", /a\+b/), match("a", /^+/), match("+", /^+/), match("?", /^?/) }"""),
      c("172", r"""BEGIN { print match("abc", /(^a)/), match("abc", /(c$)/), match("a^b", /a^b/), match("a^b", /a\^b/) }"""),
      c("173", r"""BEGIN { print match("ab", /(a)(b)\1/), match("aa", /(a)\1/), match("a1", /a\1/) }"""),
      c("174", "BEGIN { print match(\"é\", /[é]/), match(\"é\", /[^é]/), match(\"aé\", /[a-é]+/), RLENGTH }"),
      c("175", "BEGIN { print match(\"abc\", /[[:alpha:]]+/), RLENGTH, match(\"a1\", /[[:digit:][:alpha:]]+/), RLENGTH }"),
      c(
        "176",
        r"""BEGIN { print match("a-b", /[a\-b]+/), RLENGTH, match("a]b", /[]a]+/), RLENGTH, match("a^b", /[\^a]+/), RLENGTH }""",
      ),
      c("177", r"""BEGIN { print match("a.b", /a[.]b/), match("a\\b", /a[\\]b/), match("a/b", /a[/]b/) }"""),
    ],
  )
  out
}

# Program files: errors name the file and its lines.
pure program_file_errors() -> List[Case] {
  var out: List[Case] = []
  let sources = [
    "BEGIN { print 1",
    "BEGIN { print 1\n",
    "BEGIN { print 1 +",
    "BEGIN { print 1 +\n",
    "BEGIN { x = ( }\n",
    "BEGIN {\n x = 1\n y = = 2\n}\n",
    "BEGIN\n{ print 1 }\n",
    "function f(\n",
    "function f(a\n",
    "BEGIN { print \"abc\n }\n",
    "BEGIN { print /abc\n }\n",
    "BEGIN { x = 1 ||\n",
    "BEGIN { getline < }\n",
    "BEGIN { print 1 }\n}\n",
    "BEGIN { print 1 }\nEND",
    "BEGIN { print 1 }\nEND\n",
    "{ print\n",
    "/x/,\n",
    "BEGIN { @ }\n",
    "BEGIN { f(1 }\n",
    "x = 1\n",
    "BEGIN { a[ }\n",
    "\n\n\nBEGIN { ) }\n",
    "# c\nBEGIN { ) }\n",
    "BEGIN { print 1 }\n\n\nBEGIN { ) }",
    "BEGIN { print 1/0 }\n",
    "BEGIN { x = \"a\\\n}\n",
    "BEGIN { printf }\n",
    "BEGIN { print substr(1) }\n",
    "function f(x) { return }\nBEGIN { f( }\n",
    "BEGIN { next }\n",
    "BEGIN { return }\n",
    "{ getline < }\n",
    "BEGIN { if }\n",
    "BEGIN { for (;;) }\n",
    "BEGIN { while () x }\n",
  ]
  for index in range(sources.len()) {
    out += [r(f"file_syntax_{index + 1:02}", ["-f", "prog.awk"], files: [{name: "prog.awk", text: sources[index]}])]
  }

  out
}

# Program files, @include and the -i option.
pure program_files_and_includes() -> List[Case] {
  var out: List[Case] = []
  out += [
    r("include_basic", ["@include \"lib.awk\"\nBEGIN { print f(4) }"], files: [{name: "lib.awk", text: lib_double}]),
  ]
  out += [
    r("include_suffix_added", ["@include \"lib\"\nBEGIN { print f(4) }"], files: [{name: "lib.awk", text: lib_double}]),
  ]
  out += [r("include_missing", ["@include \"nolib\"\nBEGIN { print 1 }"])]
  out += [r("include_missing_second_line", ["BEGIN { print 1 }\n@include \"nolib\"\n"])]
  out += [
    r(
      "include_twice_once",
      [
        "@include \"lib.awk\"\n@include \"lib.awk\"\nBEGIN { print f(4) }",
      ],
      files: [
        {
          name: "lib.awk",
          text: lib_double,
        },
      ],
    ),
  ]
  out += [
    r(
      "include_cycle",
      [
        "@include \"a.awk\"\nBEGIN { print fa(), fb() }",
      ],
      files: [
        {
          name: "a.awk",
          text: "@include \"b.awk\"\nfunction fa() { return \"a\" }\n",
        },
        {
          name: "b.awk",
          text: "@include \"a.awk\"\nfunction fb() { return \"b\" }\n",
        },
      ],
    ),
  ]
  out += [
    r(
      "include_error_in_file",
      [
        "@include \"lib.awk\"\nBEGIN { print f(4) }",
      ],
      files: [
        {
          name: "lib.awk",
          text: "function f(x) { return x * 2\n",
        },
      ],
    ),
  ]
  out += [
    r(
      "include_between_rules",
      [
        "BEGIN { print \"main\" }\n@include \"lib.awk\"\nBEGIN { print \"end\" }",
      ],
      files: [
        {
          name: "lib.awk",
          text: lib_print,
        },
      ],
    ),
  ]
  out += [
    r(
      "include_indented",
      [
        "   @include   \"lib.awk\"   \nBEGIN { print \"end\" }",
      ],
      files: [
        {
          name: "lib.awk",
          text: lib_print,
        },
      ],
    ),
  ]
  out += [
    r(
      "include_subdirectory",
      [
        "@include \"d/lib.awk\"\nBEGIN { print 2 }",
      ],
      files: [
        {
          name: "d/lib.awk",
          text: lib_print,
        },
      ],
      dirs: [
        "d",
      ],
    ),
  ]
  out += [r("include_inside_action", ["BEGIN { @include \"lib.awk\" }"], files: [{name: "lib.awk", text: lib_print}])]
  out += [
    r(
      "include_line_numbers_after",
      [
        "@include \"lib.awk\"\n\nBEGIN { print 1 / 0 }",
      ],
      files: [
        {
          name: "lib.awk",
          text: lib_double,
        },
      ],
    ),
  ]
  out += [
    r(
      "include_runtime_error_in_file",
      [
        "@include \"lib.awk\"",
      ],
      files: [
        {
          name: "lib.awk",
          text: "BEGIN { print 1 / 0 }\n",
        },
      ],
    ),
  ]
  out += [r("include_load_missing_library", ["@load \"nosuch\"\nBEGIN { print 1 }"])]
  out += [r("option_i_file", ["-i", "lib.awk", "BEGIN { print 2 }"], files: [{name: "lib.awk", text: lib_print}])]
  out += [r("option_i_long", ["--include=lib.awk", "BEGIN { print 2 }"], files: [{name: "lib.awk", text: lib_print}])]
  out += [r("option_i_suffix_added", ["-i", "lib", "BEGIN { print 2 }"], files: [{name: "lib.awk", text: lib_print}])]
  out += [r("option_i_missing", ["-i", "nolib", "BEGIN { print 2 }"])]
  out += [
    r("option_i_twice_once", ["-i", "lib", "-i", "lib", "BEGIN { }"], files: [{name: "lib.awk", text: lib_print}]),
  ]
  out += [r("option_f_suffix_added", ["-f", "lib"], files: [{name: "lib.awk", text: lib_print}])]
  out += [r("option_f_twice_runs_twice", ["-f", "lib", "-f", "lib"], files: [{name: "lib.awk", text: lib_print}])]
  out += [r("option_f_and_i_conflict", ["-f", "lib", "-i", "lib"], files: [{name: "lib.awk", text: lib_print}])]
  out += [r("option_i_and_f_conflict", ["-i", "lib", "-f", "lib"], files: [{name: "lib.awk", text: lib_print}])]
  out += [
    r(
      "option_f_includes",
      [
        "-f",
        "p.awk",
      ],
      files: [
        {
          name: "lib.awk",
          text: lib_print,
        },
        {
          name: "p.awk",
          text: "@include \"lib.awk\"\nBEGIN { print \"p\" }\n",
        },
      ],
    ),
  ]
  out += [
    r("option_f_error_label_without_suffix", ["-f", "lib"], files: [{name: "lib.awk", text: "BEGIN { print 1 / 0 }\n"}]),
  ]
  out += [
    r("option_f_error_label_dot_slash", ["-f", "./lib"], files: [{name: "lib.awk", text: "BEGIN { print 1 / 0 }\n"}]),
  ]
  out += [r("option_e_program_file", ["-E", "lib", "x"], files: [{name: "lib.awk", text: lib_print}])]
  out += [
    r(
      "option_awkpath",
      [
        "-f",
        "lib",
      ],
      files: [
        {
          name: "d/lib.awk",
          text: lib_print,
        },
      ],
      dirs: [
        "d",
      ],
      environment: [
        {
          name: "AWKPATH",
          value: "d",
        },
      ],
    ),
  ]
  out += [
    r(
      "option_awkpath_missing",
      [
        "-f",
        "lib",
      ],
      files: [
        {
          name: "d/other.awk",
          text: lib_print,
        },
      ],
      dirs: [
        "d",
      ],
      environment: [
        {
          name: "AWKPATH",
          value: "d",
        },
      ],
    ),
  ]
  out
}

# Field-splitting variables, IGNORECASE comparisons and the GNU variables.
pure gnu_variables() -> List[Case] {
  let variables = [
    {
      args: [
        "BEGIN { FIELDWIDTHS = \"2 3 1\" } { printf \"%d:\", NF; for (i = 1; i <= NF; i++) printf \"[%s]\", $i; print \"\" }",
      ],
      stdin: "abcdefgh\n",
    },
    {
      args: [
        "BEGIN { FIELDWIDTHS = \"2 3 1\" } { printf \"%d:\", NF; for (i = 1; i <= NF; i++) printf \"[%s]\", $i; print \"\" }",
      ],
      stdin: "a\n",
    },
    {
      args: [
        "BEGIN { FIELDWIDTHS = \"2 3 1\" } { printf \"%d:\", NF; for (i = 1; i <= NF; i++) printf \"[%s]\", $i; print \"\" }",
      ],
      stdin: "abc\n",
    },
    {
      args: [
        "BEGIN { FIELDWIDTHS = \"2 3 1\" } { printf \"%d:\", NF; for (i = 1; i <= NF; i++) printf \"[%s]\", $i; print \"\" }",
      ],
      stdin: "abcdef\n",
    },
    {
      args: [
        "BEGIN { FIELDWIDTHS = \"0 3\" } { printf \"%d:\", NF; for (i = 1; i <= NF; i++) printf \"[%s]\", $i; print \"\" }",
      ],
      stdin: "abcdef\n",
    },
    {
      args: [
        "BEGIN { FIELDWIDTHS = \"2 -1\" } { printf \"%d:\", NF; for (i = 1; i <= NF; i++) printf \"[%s]\", $i; print \"\" }",
      ],
      stdin: "abcdef\n",
    },
    {
      args: [
        "BEGIN { FIELDWIDTHS = \"a\" } { printf \"%d:\", NF; for (i = 1; i <= NF; i++) printf \"[%s]\", $i; print \"\" }",
      ],
      stdin: "abc\n",
    },
    {
      args: [
        "BEGIN { FIELDWIDTHS = \"3:2 4\" } { printf \"%d:\", NF; for (i = 1; i <= NF; i++) printf \"[%s]\", $i; print \"\" }",
      ],
      stdin: "abcdefghijk\n",
    },
    {
      args: [
        "BEGIN { FIELDWIDTHS = \"*\" } { printf \"%d:\", NF; for (i = 1; i <= NF; i++) printf \"[%s]\", $i; print \"\" }",
      ],
      stdin: "abcdef\n",
    },
    {
      args: [
        "BEGIN { FIELDWIDTHS = \"2 * 3\" } { printf \"%d:\", NF; for (i = 1; i <= NF; i++) printf \"[%s]\", $i; print \"\" }",
      ],
      stdin: "abcdef\n",
    },
    {
      args: [
        "BEGIN { FIELDWIDTHS = \"2 *\" } { printf \"%d:\", NF; for (i = 1; i <= NF; i++) printf \"[%s]\", $i; print \"\" }",
      ],
      stdin: "abcdef\n",
    },
    {
      args: [
        "BEGIN { FIELDWIDTHS = \"2 *\" } { printf \"%d:\", NF; for (i = 1; i <= NF; i++) printf \"[%s]\", $i; print \"\" }",
      ],
      stdin: "ab\n",
    },
    {
      args: [
        "BEGIN { FIELDWIDTHS = \"\" } { printf \"%d:\", NF; for (i = 1; i <= NF; i++) printf \"[%s]\", $i; print \"\" }",
      ],
      stdin: "abc\n",
    },
    {
      args: [
        "BEGIN { FIELDWIDTHS = \"2 3\" } { printf \"%d:\", NF; for (i = 1; i <= NF; i++) printf \"[%s]\", $i; print \"\" }",
      ],
      stdin: "\n",
    },
    {
      args: [
        "BEGIN { FIELDWIDTHS = \"1 1 1 1\" } { printf \"%d:\", NF; for (i = 1; i <= NF; i++) printf \"[%s]\", $i; print \"\" }",
      ],
      stdin: "é日本語x\n",
    },
    {
      args: [
        "BEGIN { FIELDWIDTHS = \"2.5 2\" } { printf \"%d:\", NF; for (i = 1; i <= NF; i++) printf \"[%s]\", $i; print \"\" }",
      ],
      stdin: "abcdef\n",
    },
    {
      args: [
        "BEGIN { FIELDWIDTHS = \"2 3 \" } { printf \"%d:\", NF; for (i = 1; i <= NF; i++) printf \"[%s]\", $i; print \"\" }",
      ],
      stdin: "abcdef\n",
    },
    {
      args: [
        "BEGIN { FIELDWIDTHS = \"  2   3\" } { printf \"%d:\", NF; for (i = 1; i <= NF; i++) printf \"[%s]\", $i; print \"\" }",
      ],
      stdin: "abcdef\n",
    },
    {
      args: [
        "BEGIN { FIELDWIDTHS = \"1:2\" } { printf \"%d:\", NF; for (i = 1; i <= NF; i++) printf \"[%s]\", $i; print \"\" }",
      ],
      stdin: "abcd\n",
    },
    {
      args: [
        "BEGIN { FIELDWIDTHS = \"1:2:3\" } { printf \"%d:\", NF; for (i = 1; i <= NF; i++) printf \"[%s]\", $i; print \"\" }",
      ],
      stdin: "abcd\n",
    },
    {
      args: [
        "BEGIN { FIELDWIDTHS = \":2\" } { printf \"%d:\", NF; for (i = 1; i <= NF; i++) printf \"[%s]\", $i; print \"\" }",
      ],
      stdin: "abcd\n",
    },
    {
      args: [
        "BEGIN { FIELDWIDTHS = \"1:*\" } { printf \"%d:\", NF; for (i = 1; i <= NF; i++) printf \"[%s]\", $i; print \"\" }",
      ],
      stdin: "abcd\n",
    },
    {
      args: [
        "BEGIN { FIELDWIDTHS = \"2 2\" } { printf \"%d:\", NF; for (i = 1; i <= NF; i++) printf \"[%s]\", $i; print \"\" }",
      ],
      stdin: "ab\ncd\n\nef\n",
    },
    {
      args: [
        "BEGIN { FIELDWIDTHS = \"3\" } { printf \"%d:\", NF; for (i = 1; i <= NF; i++) printf \"[%s]\", $i; print \"\" }",
      ],
      stdin: "a b c\n",
    },
    {
      args: [
        "BEGIN { FIELDWIDTHS = \"2 3\"; FS = \",\"; $0 = \"ab,cdef\"; print NF, $1 }",
      ],
      stdin: "",
    },
    {
      args: [
        "BEGIN { FS = \",\"; FIELDWIDTHS = \"2 3\"; $0 = \"ab,cdef\"; print NF, $1 }",
      ],
      stdin: "",
    },
    {
      args: [
        "BEGIN { FPAT = \"[a-z]+\"; FIELDWIDTHS = \"2 3\"; $0 = \"ab,cdef\"; print NF, $1; FS = \",\"; $0 = \"ab,cdef\"; print NF, $1; FPAT = \"[a-z]\"; $0 = \"ab,cdef\"; print NF, $1 }",
      ],
      stdin: "",
    },
    {
      args: [
        "-v",
        "FIELDWIDTHS=1 1",
        "{ print NF, $2 }",
      ],
      stdin: "abc\n",
    },
    {
      args: [
        "BEGIN { FIELDWIDTHS = \"2 2\" } { $0 = \"wxyz\"; print NF, $2; FPAT = \"x\"; $0 = \"wxyz\"; print NF; FIELDWIDTHS = \"1\"; $0 = \"wxyz\"; print NF }",
      ],
      stdin: "abcd\n",
    },
    {
      args: [
        "BEGIN { FIELDWIDTHS = \"2 3\"; n = split(\"abcdefg\", a); print n, a[1] }",
      ],
      stdin: "",
    },
    {
      args: [
        "BEGIN { FIELDWIDTHS = \"2 3\"; $0 = \"abcdef\"; $2 = \"X\"; print; print NF; NF = 1; print }",
      ],
      stdin: "",
    },
    {
      args: [
        "BEGIN { FIELDWIDTHS = \"2 3\" } { print $0; $1 = $1; print; print NF }",
      ],
      stdin: "abcdefg\n",
    },
    {
      args: [
        "BEGIN { FIELDWIDTHS = \"2 3\" } END { print $1, NF }",
      ],
      stdin: "abcdefg\n",
    },
    {
      args: [
        "BEGIN { FIELDWIDTHS = \"1 1\"; getline; print $2, NF }",
      ],
      stdin: "xyz\n",
    },
    {
      args: [
        "BEGIN { FIELDWIDTHS = \"1 1\"; getline line < \"/dev/stdin\"; print line }",
      ],
      stdin: "xyz\n",
    },
    {
      args: [
        "BEGIN { RS = \"\"; FIELDWIDTHS = \"2 2\" } { print NF; print $1 \"|\" $2 }",
      ],
      stdin: "ab\ncd\n\nef\n",
    },
    {
      args: [
        r"""BEGIN { FPAT = "([^,]*)|(\"[^\"]*\")" } { printf "%d:", NF; for (i = 1; i <= NF; i++) printf "[%s]", $i; print "" }""",
      ],
      stdin: "a,b,c\n",
    },
    {
      args: [
        "BEGIN { FPAT = \"[^,]*\" } { printf \"%d:\", NF; for (i = 1; i <= NF; i++) printf \"[%s]\", $i; print \"\"; n = patsplit($0, p, \"[^,]*\", s); printf \"patsplit %d:\", n; for (i = 1; i <= n; i++) printf \"[%s|%s]\", p[i], s[i-1]; print \"\" }",
      ],
      stdin: "a,b,c\n",
    },
    {
      args: [
        r"""BEGIN { FPAT = "([^,]*)|(\"[^\"]*\")" } { printf "%d:", NF; for (i = 1; i <= NF; i++) printf "[%s]", $i; print "" }""",
      ],
      stdin: ",a,,b,\n",
    },
    {
      args: [
        "BEGIN { FPAT = \"[^,]*\" } { printf \"%d:\", NF; for (i = 1; i <= NF; i++) printf \"[%s]\", $i; print \"\"; n = patsplit($0, p, \"[^,]*\", s); printf \"patsplit %d:\", n; for (i = 1; i <= n; i++) printf \"[%s|%s]\", p[i], s[i-1]; print \"\" }",
      ],
      stdin: ",a,,b,\n",
    },
    {
      args: [
        r"""BEGIN { FPAT = "([^,]*)|(\"[^\"]*\")" } { printf "%d:", NF; for (i = 1; i <= NF; i++) printf "[%s]", $i; print "" }""",
      ],
      stdin: "a,,b\n",
    },
    {
      args: [
        "BEGIN { FPAT = \"[^,]*\" } { printf \"%d:\", NF; for (i = 1; i <= NF; i++) printf \"[%s]\", $i; print \"\"; n = patsplit($0, p, \"[^,]*\", s); printf \"patsplit %d:\", n; for (i = 1; i <= n; i++) printf \"[%s|%s]\", p[i], s[i-1]; print \"\" }",
      ],
      stdin: "a,,b\n",
    },
    {
      args: [
        r"""BEGIN { FPAT = "([^,]*)|(\"[^\"]*\")" } { printf "%d:", NF; for (i = 1; i <= NF; i++) printf "[%s]", $i; print "" }""",
      ],
      stdin: ",\n",
    },
    {
      args: [
        "BEGIN { FPAT = \"[^,]*\" } { printf \"%d:\", NF; for (i = 1; i <= NF; i++) printf \"[%s]\", $i; print \"\"; n = patsplit($0, p, \"[^,]*\", s); printf \"patsplit %d:\", n; for (i = 1; i <= n; i++) printf \"[%s|%s]\", p[i], s[i-1]; print \"\" }",
      ],
      stdin: ",\n",
    },
    {
      args: [
        r"""BEGIN { FPAT = "([^,]*)|(\"[^\"]*\")" } { printf "%d:", NF; for (i = 1; i <= NF; i++) printf "[%s]", $i; print "" }""",
      ],
      stdin: ",,\n",
    },
    {
      args: [
        "BEGIN { FPAT = \"[^,]*\" } { printf \"%d:\", NF; for (i = 1; i <= NF; i++) printf \"[%s]\", $i; print \"\"; n = patsplit($0, p, \"[^,]*\", s); printf \"patsplit %d:\", n; for (i = 1; i <= n; i++) printf \"[%s|%s]\", p[i], s[i-1]; print \"\" }",
      ],
      stdin: ",,\n",
    },
    {
      args: [
        r"""BEGIN { FPAT = "([^,]*)|(\"[^\"]*\")" } { printf "%d:", NF; for (i = 1; i <= NF; i++) printf "[%s]", $i; print "" }""",
      ],
      stdin: "\n",
    },
    {
      args: [
        "BEGIN { FPAT = \"[^,]*\" } { printf \"%d:\", NF; for (i = 1; i <= NF; i++) printf \"[%s]\", $i; print \"\"; n = patsplit($0, p, \"[^,]*\", s); printf \"patsplit %d:\", n; for (i = 1; i <= n; i++) printf \"[%s|%s]\", p[i], s[i-1]; print \"\" }",
      ],
      stdin: "\n",
    },
    {
      args: [
        r"""BEGIN { FPAT = "([^,]*)|(\"[^\"]*\")" } { printf "%d:", NF; for (i = 1; i <= NF; i++) printf "[%s]", $i; print "" }""",
      ],
      stdin: "abc\n",
    },
    {
      args: [
        "BEGIN { FPAT = \"[^,]*\" } { printf \"%d:\", NF; for (i = 1; i <= NF; i++) printf \"[%s]\", $i; print \"\"; n = patsplit($0, p, \"[^,]*\", s); printf \"patsplit %d:\", n; for (i = 1; i <= n; i++) printf \"[%s|%s]\", p[i], s[i-1]; print \"\" }",
      ],
      stdin: "abc\n",
    },
    {
      args: [
        r"""BEGIN { FPAT = "([^,]*)|(\"[^\"]*\")" } { printf "%d:", NF; for (i = 1; i <= NF; i++) printf "[%s]", $i; print "" }""",
      ],
      stdin: "\"x,y\",z\n",
    },
    {
      args: [
        "BEGIN { FPAT = \"[^,]*\" } { printf \"%d:\", NF; for (i = 1; i <= NF; i++) printf \"[%s]\", $i; print \"\"; n = patsplit($0, p, \"[^,]*\", s); printf \"patsplit %d:\", n; for (i = 1; i <= n; i++) printf \"[%s|%s]\", p[i], s[i-1]; print \"\" }",
      ],
      stdin: "\"x,y\",z\n",
    },
    {
      args: [
        r"""BEGIN { FPAT = "([^,]*)|(\"[^\"]*\")" } { printf "%d:", NF; for (i = 1; i <= NF; i++) printf "[%s]", $i; print "" }""",
      ],
      stdin: "a,\"b,c\",\n",
    },
    {
      args: [
        "BEGIN { FPAT = \"[^,]*\" } { printf \"%d:\", NF; for (i = 1; i <= NF; i++) printf \"[%s]\", $i; print \"\"; n = patsplit($0, p, \"[^,]*\", s); printf \"patsplit %d:\", n; for (i = 1; i <= n; i++) printf \"[%s|%s]\", p[i], s[i-1]; print \"\" }",
      ],
      stdin: "a,\"b,c\",\n",
    },
    {
      args: [
        r"""BEGIN { FPAT = "([^,]*)|(\"[^\"]*\")" } { printf "%d:", NF; for (i = 1; i <= NF; i++) printf "[%s]", $i; print "" }""",
      ],
      stdin: "a b  c\n",
    },
    {
      args: [
        "BEGIN { FPAT = \"[^,]*\" } { printf \"%d:\", NF; for (i = 1; i <= NF; i++) printf \"[%s]\", $i; print \"\"; n = patsplit($0, p, \"[^,]*\", s); printf \"patsplit %d:\", n; for (i = 1; i <= n; i++) printf \"[%s|%s]\", p[i], s[i-1]; print \"\" }",
      ],
      stdin: "a b  c\n",
    },
    {
      args: [
        "BEGIN { FPAT = \"[a-z]+\" } { print NF, $1, $2, $3 }",
      ],
      stdin: "abc,def;ghi\n",
    },
    {
      args: [
        "BEGIN { FPAT = \"[0-9]*\" } { printf \"%d:\", NF; for (i = 1; i <= NF; i++) printf \"[%s]\", $i; print \"\" }",
      ],
      stdin: "ab12cd\n",
    },
    {
      args: [
        "BEGIN { FPAT = \"\" } { print NF }",
      ],
      stdin: "ab\n",
    },
    {
      args: [
        "BEGIN { FPAT = \"(\" } { print NF }",
      ],
      stdin: "ab\n",
    },
    {
      args: [
        "BEGIN { FPAT = \"[a-z]+\"; IGNORECASE = 1 } { print NF }",
      ],
      stdin: "aBc DeF\n",
    },
    {
      args: [
        "BEGIN { FPAT = \"[0-9]+\" } { $2 = \"X\"; print; print NF }",
      ],
      stdin: "a1b22c333\n",
    },
    {
      args: [
        "BEGIN { FPAT = \"[0-9]+\"; OFS = \"-\" } { $1 = $1; print }",
      ],
      stdin: "a1b22c333\n",
    },
    {
      args: [
        "BEGIN { IGNORECASE = 1 } { print ($1 == \"HELLO\"), ($1 < \"hello\"), ($1 > \"HELLO\"), ($1 != \"hello\"), index($0, \"WORLD\"), match($0, /BAR/) }",
      ],
      stdin: "Hello World\nfoo BAR baz\n",
    },
    {
      args: [
        "BEGIN { IGNORECASE = 1; print \"A\" == \"a\", \"A\" < \"b\", \"Z\" > \"a\", \"é\" == \"É\", \"abc\" ~ \"B\" }",
      ],
      stdin: "",
    },
    {
      args: [
        "BEGIN { IGNORECASE = 1; print (\"a\" < \"B\"), (\"B\" < \"a\"), (\"a\" <= \"A\"), (\"a\" >= \"A\") }",
      ],
      stdin: "",
    },
    {
      args: [
        "BEGIN { IGNORECASE = 1; print (10 == 10.0), (\"10\" == 10), (\"abc\" == \"ABC\") }",
      ],
      stdin: "",
    },
    {
      args: [
        "BEGIN { IGNORECASE = 1; x = \"Hello\"; print (x == \"hello\") ? \"yes\" : \"no\" }",
      ],
      stdin: "",
    },
    {
      args: [
        "BEGIN { IGNORECASE = 1; if (\"ABC\" == \"abc\") print \"eq\"; else print \"ne\" }",
      ],
      stdin: "",
    },
    {
      args: [
        "BEGIN { IGNORECASE = 0; print \"A\" == \"a\"; IGNORECASE = 1; print \"A\" == \"a\"; IGNORECASE = \"0\"; print \"A\" == \"a\"; IGNORECASE = \"\"; print \"A\" == \"a\"; IGNORECASE = \"x\"; print \"A\" == \"a\" }",
      ],
      stdin: "",
    },
    {
      args: [
        "BEGIN { IGNORECASE = 1; a[\"Key\"]; print (\"key\" in a); n = split(\"aXbxc\", p, \"x\"); print n; print toupper(\"é\") }",
      ],
      stdin: "",
    },
    {
      args: [
        "BEGIN { IGNORECASE = 1; print index(\"ÀBC\", \"àb\"), length(\"ÀBC\") }",
      ],
      stdin: "",
    },
    {
      args: [
        "BEGIN { IGNORECASE = 1 } $1 == \"x\" { print \"m\" }",
      ],
      stdin: "X\nx\ny\n",
    },
    {
      args: [
        "BEGIN { IGNORECASE = 1 } $0 == \"x\" { print \"m\" }",
      ],
      stdin: "X\nx\ny\n",
    },
    {
      args: [
        "BEGIN { IGNORECASE = 1 } /x/ { print \"m\" } $1 ~ \"X\" { print \"n\" }",
      ],
      stdin: "X\nx\ny\n",
    },
    {
      args: [
        "BEGIN { IGNORECASE = 1 } { print ($1 < $2) }",
      ],
      stdin: "a B\nB a\nA a\n",
    },
    {
      args: [
        "BEGIN { IGNORECASE = 1 } { print ($1 < $2) }",
      ],
      stdin: "10 9\n9 10\n",
    },
    {
      args: [
        r"""BEGIN { printf "[%s][%s][%s][%s][%s][%s][%s][%s][%s][%s]\n", BINMODE, LINT, TEXTDOMAIN, IGNORECASE, FPAT, FIELDWIDTHS, ERRNO, PREC, ROUNDMODE, ARGIND; print typeof(BINMODE), typeof(IGNORECASE), typeof(ERRNO), typeof(FPAT), typeof(PREC), typeof(RT), typeof(FILENAME), typeof(NF) }""",
      ],
      stdin: "",
    },
    {
      args: [
        "BEGIN { print ARGIND } { print ARGIND, FILENAME } END { print ARGIND }",
      ],
      stdin: "a\n",
    },
    {
      args: [
        "{ print ARGIND, FILENAME, FNR }",
        "/dev/stdin",
        "/dev/stdin",
      ],
      stdin: "",
    },
    {
      args: [
        "{ print ARGIND, FILENAME }",
        "-",
      ],
      stdin: "x\n",
    },
    {
      args: [
        "{ print ARGIND }",
        "v=1",
        "-",
        "w=2",
      ],
      stdin: "x\n",
    },
    {
      args: [
        "END { print ARGIND, FILENAME }",
        "/dev/null",
        "/dev/null",
      ],
      stdin: "x\n",
    },
    {
      args: [
        "BEGIN { ARGIND = 5; print ARGIND }",
      ],
      stdin: "",
    },
    {
      args: [
        "BEGIN { getline; print ARGIND, FILENAME }",
      ],
      stdin: "q\n",
    },
    {
      args: [
        "BEGIN { print IGNORECASE; IGNORECASE = \"yes\"; print IGNORECASE, \"A\" == \"a\" }",
      ],
      stdin: "",
    },
    {
      args: [
        "BEGIN { print length(FPAT), FPAT }",
      ],
      stdin: "",
    },
  ]
  let out: List[Case] = collect {
    for index in range(variables.len()) {
      yield r(f"gnu_{index + 1:03}", variables[index].args, stdin: variables[index].stdin)
    }
  }
  out
}

# Dialect options: --posix and --traditional narrow the language.
pure dialect_options() -> List[Case] {
  let dialects = [
    {
      args: [
        "--posix",
        "BEGIN { print 0x10, 011, 1e3 }",
      ],
      stdin: "",
    },
    {
      args: [
        "--posix",
        "BEGIN { print 2 ** 3; x = 2; x **= 3; print x }",
      ],
      stdin: "",
    },
    {
      args: [
        "--posix",
        "func f(x) { return x } BEGIN { print f(1) }",
      ],
      stdin: "",
    },
    {
      args: [
        "--posix",
        "BEGIN { IGNORECASE = 1; print \"A\" == \"a\", \"a\" ~ /A/ }",
      ],
      stdin: "",
    },
    {
      args: [
        "--posix",
        r"""BEGIN { print "\x41" }""",
      ],
      stdin: "",
    },
    {
      args: [
        "--posix",
        "BEGIN { RS = \"ab\" } { print NR \": \" $0 }",
      ],
      stdin: "1ab2ab3",
    },
    {
      args: [
        "--posix",
        "-Ft",
        "{ print $1 }",
      ],
      stdin: "atb\ta\n",
    },
    {
      args: [
        "--posix",
        "BEGIN { print gensub(/a/, \"b\", \"g\", \"aaa\") }",
      ],
      stdin: "",
    },
    {
      args: [
        "--posix",
        "BEGIN { print length(a); a[1]; print length(a) }",
      ],
      stdin: "",
    },
    {
      args: [
        "--posix",
        "BEGIN { print toupper(\"abc\"), substr(\"hello\", 2, 3), index(\"abc\", \"b\") }",
      ],
      stdin: "",
    },
    {
      args: [
        "--posix",
        r"""BEGIN { printf "%c|%c|%5.2f|%i\n", 65, "hello", 3.14159, 42 }""",
      ],
      stdin: "",
    },
    {
      args: [
        "--posix",
        "BEGIN { print systime() > 0 }",
      ],
      stdin: "",
    },
    {
      args: [
        "--posix",
        "BEGIN { print strftime(\"%Y\", 0, 1) }",
      ],
      stdin: "",
    },
    {
      args: [
        "--posix",
        "BEGIN { print and(5, 3) }",
      ],
      stdin: "",
    },
    {
      args: [
        "--posix",
        "BEGIN { print length() }",
      ],
      stdin: "abc\n",
    },
    {
      args: [
        "--posix",
        "{ nextfile; print }",
      ],
      stdin: "a\nb\n",
    },
    {
      args: [
        "--posix",
        "BEGIN { delete a; a[1] = 1; delete a; print length(a) }",
      ],
      stdin: "",
    },
    {
      args: [
        "--posix",
        "BEGIN { print substr(\"hello\", 0), substr(\"hello\", -1, 3) }",
      ],
      stdin: "",
    },
    {
      args: [
        "--posix",
        r"""BEGIN { printf "%s %s\n", "a" }""",
      ],
      stdin: "",
    },
    {
      args: [
        "--posix",
        "BEGIN { x[\"a\"]; if (\"a\" in x) print \"in\" }",
      ],
      stdin: "",
    },
    {
      args: [
        "--posix",
        "BEGIN { \"echo hi\" | getline; print }",
      ],
      stdin: "",
    },
    {
      args: [
        "--posix",
        "BEGIN { print > \"/dev/stdout\" }",
      ],
      stdin: "",
    },
    {
      args: [
        "--posix",
        "BEGIN { print \"x\" > \"/dev/stderr\" }",
      ],
      stdin: "",
    },
    {
      args: [
        "--posix",
        "BEGIN { print ENVIRON[\"HOME\"] != \"\" }",
      ],
      stdin: "",
    },
    {
      args: [
        "--posix",
        "BEGIN { PROCINFO[\"x\"] = 1; print PROCINFO[\"x\"] }",
      ],
      stdin: "",
    },
    {
      args: [
        "--posix",
        "BEGIN { print RT \"|\" }",
      ],
      stdin: "",
    },
    {
      args: [
        "--posix",
        "BEGIN { print 1,2 > \"/dev/null\"; print close(\"/dev/null\") }",
      ],
      stdin: "",
    },
    {
      args: [
        "--posix",
        "BEGIN { a = \"x\"; print a++ }",
      ],
      stdin: "",
    },
    {
      args: [
        "--posix",
        "BEGIN { print 1==1 }",
      ],
      stdin: "",
    },
    {
      args: [
        "--posix",
        "BEGIN { getline line < \"/nonexistent\"; print \"ok\" }",
      ],
      stdin: "",
    },
    {
      args: [
        "--posix",
        "BEGIN { print -0 }",
      ],
      stdin: "",
    },
    {
      args: [
        "--posix",
        "BEGIN { print 1e6, 1e-6, 123456789, 0.1 + 0.2 }",
      ],
      stdin: "",
    },
    {
      args: [
        "--posix",
        "BEGIN { print index(\"abc\", \"c\"); print \"a\" \"b\" }",
      ],
      stdin: "",
    },
    {
      args: [
        "--posix",
        "BEGIN { FS = \",\" } { print $2 }",
      ],
      stdin: "a,b\n",
    },
    {
      args: [
        "--posix",
        "BEGIN { print 010 + 0, \"010\" + 0 }",
      ],
      stdin: "",
    },
    {
      args: [
        "--posix",
        "BEGIN { $0 = \"a b\"; $3 = \"c\"; print NF }",
      ],
      stdin: "",
    },
    {
      args: [
        "--posix",
        "BEGIN { print substr(\"abc\", 2^53) \"|\" }",
      ],
      stdin: "",
    },
    {
      args: [
        "--posix",
        "function f(a) { a[1] = 1 } BEGIN { f(x); print length(x) }",
      ],
      stdin: "",
    },
    {
      args: [
        "--posix",
        "BEGIN { if (!(3 in a)) print \"no\"; print length(a) }",
      ],
      stdin: "",
    },
    {
      args: [
        "--posix",
        r"""BEGIN { printf "a\0b\n" }""",
      ],
      stdin: "",
    },
    {
      args: [
        "--posix",
        r"""BEGIN { print "a\qb" }""",
      ],
      stdin: "",
    },
    {
      args: [
        "--posix",
        r"""BEGIN { print "a\/b" }""",
      ],
      stdin: "",
    },
    {
      args: [
        "--posix",
        "BEGIN { print substr(\"x\", 1, -1) \"|\" }",
      ],
      stdin: "",
    },
    {
      args: [
        "--traditional",
        "BEGIN { print 0x10, 011, 1e3 }",
      ],
      stdin: "",
    },
    {
      args: [
        "--traditional",
        "BEGIN { print 2 ** 3; x = 2; x **= 3; print x }",
      ],
      stdin: "",
    },
    {
      args: [
        "--traditional",
        "func f(x) { return x } BEGIN { print f(1) }",
      ],
      stdin: "",
    },
    {
      args: [
        "--traditional",
        "BEGIN { IGNORECASE = 1; print \"A\" == \"a\", \"a\" ~ /A/ }",
      ],
      stdin: "",
    },
    {
      args: [
        "--traditional",
        r"""BEGIN { print "\x41" }""",
      ],
      stdin: "",
    },
    {
      args: [
        "--traditional",
        "BEGIN { RS = \"ab\" } { print NR \": \" $0 }",
      ],
      stdin: "1ab2ab3",
    },
    {
      args: [
        "--traditional",
        "-Ft",
        "{ print $1 }",
      ],
      stdin: "atb\ta\n",
    },
    {
      args: [
        "--traditional",
        "BEGIN { print gensub(/a/, \"b\", \"g\", \"aaa\") }",
      ],
      stdin: "",
    },
    {
      args: [
        "--traditional",
        "BEGIN { print length(a); a[1]; print length(a) }",
      ],
      stdin: "",
    },
    {
      args: [
        "--traditional",
        "BEGIN { print toupper(\"abc\"), substr(\"hello\", 2, 3), index(\"abc\", \"b\") }",
      ],
      stdin: "",
    },
    {
      args: [
        "--traditional",
        r"""BEGIN { printf "%c|%c|%5.2f|%i\n", 65, "hello", 3.14159, 42 }""",
      ],
      stdin: "",
    },
    {
      args: [
        "--traditional",
        "BEGIN { print systime() > 0 }",
      ],
      stdin: "",
    },
    {
      args: [
        "--traditional",
        "BEGIN { print strftime(\"%Y\", 0, 1) }",
      ],
      stdin: "",
    },
    {
      args: [
        "--traditional",
        "BEGIN { print and(5, 3) }",
      ],
      stdin: "",
    },
    {
      args: [
        "--traditional",
        "BEGIN { print length() }",
      ],
      stdin: "abc\n",
    },
    {
      args: [
        "--traditional",
        "{ nextfile; print }",
      ],
      stdin: "a\nb\n",
    },
    {
      args: [
        "--traditional",
        "BEGIN { delete a; a[1] = 1; delete a; print length(a) }",
      ],
      stdin: "",
    },
    {
      args: [
        "--traditional",
        "BEGIN { print substr(\"hello\", 0), substr(\"hello\", -1, 3) }",
      ],
      stdin: "",
    },
    {
      args: [
        "--traditional",
        r"""BEGIN { printf "%s %s\n", "a" }""",
      ],
      stdin: "",
    },
    {
      args: [
        "--traditional",
        "BEGIN { x[\"a\"]; if (\"a\" in x) print \"in\" }",
      ],
      stdin: "",
    },
    {
      args: [
        "--traditional",
        "BEGIN { \"echo hi\" | getline; print }",
      ],
      stdin: "",
    },
    {
      args: [
        "--traditional",
        "BEGIN { print > \"/dev/stdout\" }",
      ],
      stdin: "",
    },
    {
      args: [
        "--traditional",
        "BEGIN { print \"x\" > \"/dev/stderr\" }",
      ],
      stdin: "",
    },
    {
      args: [
        "--traditional",
        "BEGIN { print ENVIRON[\"HOME\"] != \"\" }",
      ],
      stdin: "",
    },
    {
      args: [
        "--traditional",
        "BEGIN { PROCINFO[\"x\"] = 1; print PROCINFO[\"x\"] }",
      ],
      stdin: "",
    },
    {
      args: [
        "--traditional",
        "BEGIN { print RT \"|\" }",
      ],
      stdin: "",
    },
    {
      args: [
        "--traditional",
        "BEGIN { print 1,2 > \"/dev/null\"; print close(\"/dev/null\") }",
      ],
      stdin: "",
    },
    {
      args: [
        "--traditional",
        "BEGIN { a = \"x\"; print a++ }",
      ],
      stdin: "",
    },
    {
      args: [
        "--traditional",
        "BEGIN { print 1==1 }",
      ],
      stdin: "",
    },
    {
      args: [
        "--traditional",
        "BEGIN { getline line < \"/nonexistent\"; print \"ok\" }",
      ],
      stdin: "",
    },
    {
      args: [
        "--traditional",
        "BEGIN { print -0 }",
      ],
      stdin: "",
    },
    {
      args: [
        "--traditional",
        "BEGIN { print 1e6, 1e-6, 123456789, 0.1 + 0.2 }",
      ],
      stdin: "",
    },
    {
      args: [
        "--traditional",
        "BEGIN { print index(\"abc\", \"c\"); print \"a\" \"b\" }",
      ],
      stdin: "",
    },
    {
      args: [
        "--traditional",
        "BEGIN { FS = \",\" } { print $2 }",
      ],
      stdin: "a,b\n",
    },
    {
      args: [
        "--traditional",
        "BEGIN { print 010 + 0, \"010\" + 0 }",
      ],
      stdin: "",
    },
    {
      args: [
        "--traditional",
        "BEGIN { $0 = \"a b\"; $3 = \"c\"; print NF }",
      ],
      stdin: "",
    },
    {
      args: [
        "--traditional",
        "BEGIN { print substr(\"abc\", 2^53) \"|\" }",
      ],
      stdin: "",
    },
    {
      args: [
        "--traditional",
        "function f(a) { a[1] = 1 } BEGIN { f(x); print length(x) }",
      ],
      stdin: "",
    },
    {
      args: [
        "--traditional",
        "BEGIN { if (!(3 in a)) print \"no\"; print length(a) }",
      ],
      stdin: "",
    },
    {
      args: [
        "--traditional",
        r"""BEGIN { printf "a\0b\n" }""",
      ],
      stdin: "",
    },
    {
      args: [
        "--traditional",
        r"""BEGIN { print "a\qb" }""",
      ],
      stdin: "",
    },
    {
      args: [
        "--traditional",
        r"""BEGIN { print "a\/b" }""",
      ],
      stdin: "",
    },
    {
      args: [
        "--traditional",
        "BEGIN { print substr(\"x\", 1, -1) \"|\" }",
      ],
      stdin: "",
    },
    {
      args: [
        "--posix",
        "BEGIN { IGNORECASE = 1; IGNORECASE++; print IGNORECASE, BINMODE }",
      ],
      stdin: "",
    },
    {
      args: [
        "--posix",
        "BEGIN { FIELDWIDTHS = \"2 2\"; FPAT = \"x\" } { print NF, $1 }",
      ],
      stdin: "abcd\n",
    },
    {
      args: [
        "--posix",
        "{ print RT \"|\" ERRNO \"|\" ARGIND \"|\" TEXTDOMAIN \"|\" length(PROCINFO) }",
      ],
      stdin: "a\n",
    },
    {
      args: [
        "--posix",
        "function and(a, b) { return a \"&\" b } BEGIN { print and(1, 2) }",
      ],
      stdin: "",
    },
    {
      args: [
        "--posix",
        "function gensub(a) { return \"g\" a } BEGIN { print gensub(\"x\") }",
      ],
      stdin: "",
    },
    {
      args: [
        "--posix",
        "BEGIN { x = asort(a); print x }",
      ],
      stdin: "",
    },
    {
      args: [
        "--posix",
        "BEGIN { print typeof(x) }",
      ],
      stdin: "",
    },
    {
      args: [
        "--posix",
        "BEGIN { xor = 3; print xor, systime }",
      ],
      stdin: "",
    },
    {
      args: [
        "--posix",
        "BEGIN { print length(\"abc\"), toupper(\"x\"), sprintf(\"%d\", 3) }",
      ],
      stdin: "",
    },
    {
      args: [
        "--posix",
        "-v",
        "IGNORECASE=1",
        "{ print $1 }",
      ],
      stdin: "a b\n",
    },
    {
      args: [
        "--posix",
        "-v",
        "FPAT=x",
        "BEGIN { print 1 }",
      ],
      stdin: "",
    },
    {
      args: [
        "--posix",
        r"""BEGIN { print "\x41\101\n" }""",
      ],
      stdin: "",
    },
    {
      args: [
        "--posix",
        "BEGIN { n = split(\"a b c\", arr); print n, length(arr) }",
      ],
      stdin: "",
    },
    {
      args: [
        "--posix",
        "BEGIN { print 2 ^ 3, 2 ** 3 }",
      ],
      stdin: "",
    },
    {
      args: [
        "--posix",
        "BEGIN { print 0x1f + 1, 0777 + 1 }",
      ],
      stdin: "",
    },
    {
      args: [
        "--posix",
        "-F",
        "t",
        "{ print NF }",
      ],
      stdin: "a b\nc\n",
    },
    {
      args: [
        "--posix",
        r"""BEGIN { RS = "\n\n" } { print NR ":" $0 }""",
      ],
      stdin: "a\n\nb\n",
    },
    {
      args: [
        "--posix",
        "BEGIN { RS = \"xy\" } { print NR \":\" $0 }",
      ],
      stdin: "1xy2xy3",
    },
    {
      args: [
        "--posix",
        "BEGIN { RS = \"\" } { print NR \":\" $0 }",
      ],
      stdin: "a\nb\n\nc\n",
    },
    {
      args: [
        "--traditional",
        "BEGIN { IGNORECASE = 1; IGNORECASE++; print IGNORECASE, BINMODE }",
      ],
      stdin: "",
    },
    {
      args: [
        "--traditional",
        "BEGIN { FIELDWIDTHS = \"2 2\"; FPAT = \"x\" } { print NF, $1 }",
      ],
      stdin: "abcd\n",
    },
    {
      args: [
        "--traditional",
        "{ print RT \"|\" ERRNO \"|\" ARGIND \"|\" TEXTDOMAIN \"|\" length(PROCINFO) }",
      ],
      stdin: "a\n",
    },
    {
      args: [
        "--traditional",
        "function and(a, b) { return a \"&\" b } BEGIN { print and(1, 2) }",
      ],
      stdin: "",
    },
    {
      args: [
        "--traditional",
        "function gensub(a) { return \"g\" a } BEGIN { print gensub(\"x\") }",
      ],
      stdin: "",
    },
    {
      args: [
        "--traditional",
        "BEGIN { x = asort(a); print x }",
      ],
      stdin: "",
    },
    {
      args: [
        "--traditional",
        "BEGIN { print typeof(x) }",
      ],
      stdin: "",
    },
    {
      args: [
        "--traditional",
        "BEGIN { xor = 3; print xor, systime }",
      ],
      stdin: "",
    },
    {
      args: [
        "--traditional",
        "BEGIN { print length(\"abc\"), toupper(\"x\"), sprintf(\"%d\", 3) }",
      ],
      stdin: "",
    },
    {
      args: [
        "--traditional",
        "-v",
        "IGNORECASE=1",
        "{ print $1 }",
      ],
      stdin: "a b\n",
    },
    {
      args: [
        "--traditional",
        "-v",
        "FPAT=x",
        "BEGIN { print 1 }",
      ],
      stdin: "",
    },
    {
      args: [
        "--traditional",
        r"""BEGIN { print "\x41\101\n" }""",
      ],
      stdin: "",
    },
    {
      args: [
        "--traditional",
        "BEGIN { n = split(\"a b c\", arr); print n, length(arr) }",
      ],
      stdin: "",
    },
    {
      args: [
        "--traditional",
        "BEGIN { print 2 ^ 3, 2 ** 3 }",
      ],
      stdin: "",
    },
    {
      args: [
        "--traditional",
        "BEGIN { print 0x1f + 1, 0777 + 1 }",
      ],
      stdin: "",
    },
    {
      args: [
        "--traditional",
        "-F",
        "t",
        "{ print NF }",
      ],
      stdin: "a b\nc\n",
    },
    {
      args: [
        "--traditional",
        r"""BEGIN { RS = "\n\n" } { print NR ":" $0 }""",
      ],
      stdin: "a\n\nb\n",
    },
    {
      args: [
        "--traditional",
        "BEGIN { RS = \"xy\" } { print NR \":\" $0 }",
      ],
      stdin: "1xy2xy3",
    },
    {
      args: [
        "--traditional",
        "BEGIN { RS = \"\" } { print NR \":\" $0 }",
      ],
      stdin: "a\nb\n\nc\n",
    },
    {
      args: [
        "-P",
        "BEGIN { IGNORECASE = 1; IGNORECASE++; print IGNORECASE, BINMODE }",
      ],
      stdin: "",
    },
    {
      args: [
        "-P",
        "BEGIN { FIELDWIDTHS = \"2 2\"; FPAT = \"x\" } { print NF, $1 }",
      ],
      stdin: "abcd\n",
    },
    {
      args: [
        "-P",
        "{ print RT \"|\" ERRNO \"|\" ARGIND \"|\" TEXTDOMAIN \"|\" length(PROCINFO) }",
      ],
      stdin: "a\n",
    },
    {
      args: [
        "-P",
        "function and(a, b) { return a \"&\" b } BEGIN { print and(1, 2) }",
      ],
      stdin: "",
    },
    {
      args: [
        "-P",
        "function gensub(a) { return \"g\" a } BEGIN { print gensub(\"x\") }",
      ],
      stdin: "",
    },
    {
      args: [
        "-P",
        "BEGIN { x = asort(a); print x }",
      ],
      stdin: "",
    },
    {
      args: [
        "-P",
        "BEGIN { print typeof(x) }",
      ],
      stdin: "",
    },
    {
      args: [
        "-P",
        "BEGIN { xor = 3; print xor, systime }",
      ],
      stdin: "",
    },
    {
      args: [
        "-P",
        "BEGIN { print length(\"abc\"), toupper(\"x\"), sprintf(\"%d\", 3) }",
      ],
      stdin: "",
    },
    {
      args: [
        "-P",
        "-v",
        "IGNORECASE=1",
        "{ print $1 }",
      ],
      stdin: "a b\n",
    },
    {
      args: [
        "-P",
        "-v",
        "FPAT=x",
        "BEGIN { print 1 }",
      ],
      stdin: "",
    },
    {
      args: [
        "-P",
        r"""BEGIN { print "\x41\101\n" }""",
      ],
      stdin: "",
    },
    {
      args: [
        "-P",
        "BEGIN { n = split(\"a b c\", arr); print n, length(arr) }",
      ],
      stdin: "",
    },
    {
      args: [
        "-P",
        "BEGIN { print 2 ^ 3, 2 ** 3 }",
      ],
      stdin: "",
    },
    {
      args: [
        "-P",
        "BEGIN { print 0x1f + 1, 0777 + 1 }",
      ],
      stdin: "",
    },
    {
      args: [
        "-P",
        "-F",
        "t",
        "{ print NF }",
      ],
      stdin: "a b\nc\n",
    },
    {
      args: [
        "-P",
        r"""BEGIN { RS = "\n\n" } { print NR ":" $0 }""",
      ],
      stdin: "a\n\nb\n",
    },
    {
      args: [
        "-P",
        "BEGIN { RS = \"xy\" } { print NR \":\" $0 }",
      ],
      stdin: "1xy2xy3",
    },
    {
      args: [
        "-P",
        "BEGIN { RS = \"\" } { print NR \":\" $0 }",
      ],
      stdin: "a\nb\n\nc\n",
    },
    {
      args: [
        "-c",
        "BEGIN { IGNORECASE = 1; IGNORECASE++; print IGNORECASE, BINMODE }",
      ],
      stdin: "",
    },
    {
      args: [
        "-c",
        "BEGIN { FIELDWIDTHS = \"2 2\"; FPAT = \"x\" } { print NF, $1 }",
      ],
      stdin: "abcd\n",
    },
    {
      args: [
        "-c",
        "{ print RT \"|\" ERRNO \"|\" ARGIND \"|\" TEXTDOMAIN \"|\" length(PROCINFO) }",
      ],
      stdin: "a\n",
    },
    {
      args: [
        "-c",
        "function and(a, b) { return a \"&\" b } BEGIN { print and(1, 2) }",
      ],
      stdin: "",
    },
    {
      args: [
        "-c",
        "function gensub(a) { return \"g\" a } BEGIN { print gensub(\"x\") }",
      ],
      stdin: "",
    },
    {
      args: [
        "-c",
        "BEGIN { x = asort(a); print x }",
      ],
      stdin: "",
    },
    {
      args: [
        "-c",
        "BEGIN { print typeof(x) }",
      ],
      stdin: "",
    },
    {
      args: [
        "-c",
        "BEGIN { xor = 3; print xor, systime }",
      ],
      stdin: "",
    },
    {
      args: [
        "-c",
        "BEGIN { print length(\"abc\"), toupper(\"x\"), sprintf(\"%d\", 3) }",
      ],
      stdin: "",
    },
    {
      args: [
        "-c",
        "-v",
        "IGNORECASE=1",
        "{ print $1 }",
      ],
      stdin: "a b\n",
    },
    {
      args: [
        "-c",
        "-v",
        "FPAT=x",
        "BEGIN { print 1 }",
      ],
      stdin: "",
    },
    {
      args: [
        "-c",
        r"""BEGIN { print "\x41\101\n" }""",
      ],
      stdin: "",
    },
    {
      args: [
        "-c",
        "BEGIN { n = split(\"a b c\", arr); print n, length(arr) }",
      ],
      stdin: "",
    },
    {
      args: [
        "-c",
        "BEGIN { print 2 ^ 3, 2 ** 3 }",
      ],
      stdin: "",
    },
    {
      args: [
        "-c",
        "BEGIN { print 0x1f + 1, 0777 + 1 }",
      ],
      stdin: "",
    },
    {
      args: [
        "-c",
        "-F",
        "t",
        "{ print NF }",
      ],
      stdin: "a b\nc\n",
    },
    {
      args: [
        "-c",
        r"""BEGIN { RS = "\n\n" } { print NR ":" $0 }""",
      ],
      stdin: "a\n\nb\n",
    },
    {
      args: [
        "-c",
        "BEGIN { RS = \"xy\" } { print NR \":\" $0 }",
      ],
      stdin: "1xy2xy3",
    },
    {
      args: [
        "-c",
        "BEGIN { RS = \"\" } { print NR \":\" $0 }",
      ],
      stdin: "a\nb\n\nc\n",
    },
  ]
  let out: List[Case] = collect {
    for index in range(dialects.len()) {
      yield r(f"mode_{index + 1:03}", dialects[index].args, stdin: dialects[index].stdin)
    }
  }
  out
}

# Known deviations from the oracle. A deviation either records what this implementation prints instead (`xsh`) or
# names a channel that is not compared (`loose`); each carries the reason.
pure deviations() -> List[Deviation] {
  [
    {
      name: "printf_c_neg",
      reason: "a negative %c code is one raw byte in GNU awk; text here is UTF-8 only",
      xsh: [
        {
          channel: "stdout",
          value: "�\n",
        },
      ],
      loose: [],
    },
    {
      name: "num_string_to_number_special",
      reason: "the sign of a NaN is not carried through arithmetic",
      xsh: [
        {
          channel: "stdout",
          value: "0 0 +inf -nan 0 -nan -inf\n",
        },
      ],
      loose: [],
    },
    {
      name: "num_rand_first_value",
      reason: "the pseudo-random sequence differs from GNU awk's generator",
      xsh: [],
      loose: [
        "stdout",
      ],
    },
    {
      name: "num_rand_sequence_seeded",
      reason: "the pseudo-random sequence differs from GNU awk's generator",
      xsh: [],
      loose: [
        "stdout",
      ],
    },
    {
      name: "num_rand_int_scaled",
      reason: "the pseudo-random sequence differs from GNU awk's generator",
      xsh: [],
      loose: [
        "stdout",
      ],
    },
    {
      name: "fn_too_many_args_error",
      reason: "the BusyBox suite requires no warning for surplus function arguments",
      xsh: [],
      loose: [
        "stderr",
      ],
    },
    {
      name: "opt_non_decimal_data",
      reason: "hexadecimal and octal input strings are not supported",
      xsh: [
        {
          channel: "stdout",
          value: "",
        },
        {
          channel: "stderr",
          value: refused("non-decimal-data"),
        },
        {
          channel: "status",
          value: "2",
        },
      ],
      loose: [],
    },
    {
      name: "opt_non_decimal_data_long",
      reason: "hexadecimal and octal input strings are not supported",
      xsh: [
        {
          channel: "stdout",
          value: "",
        },
        {
          channel: "stderr",
          value: refused("non-decimal-data"),
        },
        {
          channel: "status",
          value: "2",
        },
      ],
      loose: [],
    },
    {
      name: "opt_characters_as_bytes",
      reason: "text is always UTF-8 characters",
      xsh: [
        {
          channel: "stdout",
          value: "",
        },
        {
          channel: "stderr",
          value: refused("characters-as-bytes"),
        },
        {
          channel: "status",
          value: "2",
        },
      ],
      loose: [],
    },
    {
      name: "opt_dump_variables",
      reason: "variable dumping is not supported",
      xsh: [
        {
          channel: "stdout",
          value: "",
        },
        {
          channel: "stderr",
          value: refused("dump-variables"),
        },
        {
          channel: "status",
          value: "2",
        },
      ],
      loose: [],
    },
    {
      name: "opt_profile",
      reason: "profiling is not supported",
      xsh: [
        {
          channel: "stdout",
          value: "",
        },
        {
          channel: "stderr",
          value: refused("profile"),
        },
        {
          channel: "status",
          value: "2",
        },
      ],
      loose: [],
    },
    {
      name: "opt_debug",
      reason: "the debugger is not supported",
      xsh: [
        {
          channel: "stdout",
          value: "",
        },
        {
          channel: "stderr",
          value: refused("debug"),
        },
        {
          channel: "status",
          value: "2",
        },
      ],
      loose: [],
    },
    {
      name: "bin_length",
      reason: "the invalid-multibyte-data warning is not emitted",
      xsh: [],
      loose: [
        "stderr",
      ],
    },
    {
      name: "bin_substr",
      reason: "the invalid-multibyte-data warning is not emitted",
      xsh: [],
      loose: [
        "stderr",
      ],
    },
    {
      name: "bin_toupper",
      reason: "the invalid-multibyte-data warning is not emitted",
      xsh: [],
      loose: [
        "stderr",
      ],
    },
    {
      name: "bin_match_class",
      reason: "the invalid-multibyte-data warning is not emitted",
      xsh: [],
      loose: [
        "stderr",
      ],
    },
    {
      name: "bin_index",
      reason: "the invalid-multibyte-data warning is not emitted",
      xsh: [],
      loose: [
        "stderr",
      ],
    },
    {
      name: "typing_48",
      reason: "the chain of caller names in a scalar-context failure names only the variable at the root",
      xsh: [],
      loose: [
        "stderr",
      ],
    },
    {
      name: "typing_53",
      reason: "an array element assigned an unassigned value reads as untyped",
      xsh: [
        {
          channel: "stdout",
          value: "untyped\n",
        },
      ],
      loose: [],
    },
    {
      name: "regexp_syntax_143",
      reason: "the mistyped-character-class warning is not given for dynamic regular expressions",
      xsh: [],
      loose: [
        "stderr",
      ],
    },
  ]
}

## Every case, in the order of the old table, with the known deviations applied.
export pure all() -> Result[List[Case], Error] {
  var table = [
    @patterns(),
    @fields(),
    @field_separators(),
    @records(),
    @getline_forms(),
    @printf_conversions(),
    @string_functions(),
    @numbers(),
    @arrays(),
    @user_functions(),
    @output_and_errors(),
    @uninitialized_and_options(),
    @grammar(),
    @regular_expressions(),
    @for_in_order(),
    @mixed_order(),
    @invalid_utf8(),
    @second_pass(),
    @third_pass(),
    @fourth_pass(),
    @program_file_errors(),
    @program_files_and_includes(),
    @gnu_variables(),
    @dialect_options(),
  ]
  for {name, reason, xsh, loose} in deviations() {
    let matching = [row for row in table if row.name == name]
    assert matching.len() == 1, f"deviation for a missing case: {name}"
    table = [if row.name == name { {...row, xsh, loose, reason} } else { row } for row in table]
  }

  Ok(table)
}
