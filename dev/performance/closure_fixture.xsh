##! Generates the short-command closure fixture and computes its expected
##! output independently.
##!
##! The closure has eight leaves, sixteen intermediates importing two leaves
##! each and sixteen commands importing two intermediates each, all beside one
##! static entry and one dynamic entry that loads 64 plugins with
##! `module.load`. Every constant comes from the seeded generator of the
##! original Python fixture (`random.Random(47)`), frozen below, so the oracle
##! evaluates the same arithmetic here from the specification and never reads
##! XSH output.

## The modulus of every generated sum.
export const MODULUS = 1000003

## Number of leaf modules.
export const LEAVES = 8

## Number of intermediate modules.
export const INTERMEDIATES = 16

## Number of command modules.
export const COMMANDS = 16

## Number of plugins the dynamic entry loads.
export const PLUGINS = 64

## File name of the static entry.
export const STATIC_ENTRY = "main.xsh"

## File name of the dynamic entry.
export const DYNAMIC_ENTRY = "catalog.xsh"

## The seed the frozen constants came from.
export const SEED = 47

## Helper functions per leaf, intermediate and command in the frozen data.
export const HELPERS = 24

## Helper functions per plugin in the frozen data.
export const PLUGIN_HELPERS = 4

## The edits a fixture can carry: none, a changed leaf value, or a comment.
export const EDITS = ["none", "value", "comment"]

# The constants `random.Random(47)` drew for the default specification, one
# module per line in drawing order: name, salt, then `multiplier,offset` per
# helper. Python drew the salt with randrange(1, 997), each multiplier with
# randrange(3, 997) and each offset with randrange(1, 9973). XSH has no
# Mersenne Twister, so the values are data here; a test checks their shape
# and ranges.
const FROZEN = """
  leaf_0 361 67,7049 569,7433 587,5628 266,8396 398,6430 633,671 817,6858 677,388 983,1679 3,4323 968,7890 744,8957 12,5171 584,7008 238,3896 538,8421 370,7246 983,3966 37,9191 386,5791 618,5602 574,9423 783,3211 247,579
  leaf_1 129 344,1605 374,9476 395,8329 556,4143 102,3719 952,5487 226,7718 765,1805 794,6827 622,5785 694,4692 903,3916 831,9098 947,4286 368,8728 581,658 498,5116 579,6480 269,8510 821,3620 623,1867 645,3393 391,7953 262,9889
  leaf_2 948 574,2445 457,249 177,8962 645,1357 79,4355 526,8960 490,7138 377,544 625,4342 923,9972 532,7731 939,5161 852,365 593,3982 219,5669 444,3015 183,7698 946,3256 133,1613 142,9333 355,8641 404,1771 276,7274 3,2006
  leaf_3 425 71,6050 24,4330 45,2301 188,8384 858,8045 208,8106 543,7432 580,9296 13,1210 182,2467 946,8904 349,765 901,3843 732,1004 390,2018 25,1452 312,883 903,8977 318,3918 630,8764 157,9011 596,4476 636,9353 85,9224
  leaf_4 504 353,9119 56,1878 426,6843 365,4962 580,8016 615,2289 68,8322 122,7558 671,7435 846,293 448,9240 537,1085 803,4713 805,8032 517,1870 776,4017 363,5425 173,7579 26,9630 103,7528 965,7546 286,8928 705,390 989,9179
  leaf_5 194 846,4704 44,4314 558,7909 395,1122 742,1787 903,8534 729,9667 616,7821 553,5931 595,5107 424,3357 752,1499 964,1683 527,4998 417,5452 554,5901 874,1783 838,1527 878,6982 372,824 361,9550 888,926 950,6421 652,4390
  leaf_6 261 218,4747 217,7619 874,4908 458,7217 328,898 162,9508 494,11 31,6927 889,7495 535,7175 631,4223 304,1680 313,2030 958,2782 436,5516 512,6980 981,3843 518,9344 528,4311 323,9090 26,6215 879,9743 606,9746 709,7567
  leaf_7 632 574,2941 701,6178 837,702 188,2974 641,1277 499,6735 64,3677 475,2883 955,9797 410,74 642,2279 764,1193 576,6376 3,6298 514,7457 647,6115 751,2007 526,6562 107,1410 811,6887 424,9020 109,2865 928,8169 490,7197
  mid_00 611 851,1536 407,8594 520,5365 445,3222 326,6507 871,1223 138,7990 344,1718 261,7954 812,1519 368,488 407,1333 618,3674 531,3454 522,4222 733,5023 515,9922 119,9211 66,4701 739,2905 502,3954 417,7768 10,9652 896,6547
  mid_01 624 243,9083 386,1749 348,1054 163,9665 111,3916 867,3002 84,2322 530,2755 739,2711 82,1519 131,9652 406,5707 127,6794 304,8999 658,3598 698,5684 790,1477 659,5148 107,587 209,9161 141,5411 961,1490 856,5232 790,7029
  mid_02 519 562,9382 773,5770 819,8542 534,6972 656,7195 449,6769 748,8039 26,3192 994,5349 53,9825 963,7021 925,1657 452,9549 130,1578 869,5484 450,967 344,3072 938,6698 483,8487 489,8462 125,3760 206,433 555,8087 336,2327
  mid_03 692 170,4737 77,770 767,9907 308,725 660,104 265,5648 927,3150 571,3524 381,6074 139,3317 990,7331 633,566 818,4942 620,4909 434,1816 435,6854 358,8156 989,4208 49,9257 742,8042 238,4434 418,959 896,394 405,3126
  mid_04 785 430,6011 535,1454 356,5555 454,1111 905,1073 487,4372 68,2659 212,3727 954,6916 486,3236 306,98 119,9905 580,195 260,8740 221,8722 384,7718 941,3511 343,6562 936,629 692,9609 427,5333 833,8809 355,123 114,337
  mid_05 319 813,797 626,3583 845,8590 888,56 38,9088 605,808 395,7603 198,1471 992,4543 966,6479 525,5700 41,1070 314,9854 734,5099 56,7238 477,6665 749,5450 739,1474 262,6889 385,1610 728,6184 389,2891 305,489 34,9423
  mid_06 693 593,3136 132,9194 231,1414 10,6930 440,6821 727,6932 595,2091 160,6156 554,7538 271,2418 79,650 607,3957 835,9631 134,1156 932,288 143,2010 533,2086 629,4787 586,9875 904,6854 563,7997 630,9519 894,385 174,9795
  mid_07 555 595,2390 955,3789 871,1922 158,4672 634,7936 922,8030 474,9913 319,6713 774,7369 623,3007 16,7012 830,7985 504,6686 354,6144 572,4947 821,5035 406,6169 39,8624 278,2321 481,6429 106,1764 610,557 379,5574 682,9368
  mid_08 770 154,18 269,5755 166,652 819,6756 495,5300 154,4353 968,4197 341,6697 675,1828 213,2894 639,3777 946,4623 683,4026 474,8647 352,2558 972,8650 372,1828 921,2400 946,2912 581,3728 555,9363 805,8643 854,5250 657,8878
  mid_09 211 812,4083 974,669 377,6233 921,2818 504,2790 950,3168 415,880 483,5355 564,8840 79,4242 100,2270 873,8444 768,9495 687,3413 283,9786 401,1819 264,9059 369,1960 387,6099 667,8734 233,4767 259,9972 696,5257 586,628
  mid_10 778 995,3399 306,7309 794,5329 775,1872 152,9700 190,4267 354,4490 99,4827 215,621 786,4433 630,3557 206,8067 510,1269 393,382 673,9713 156,1744 911,6871 311,3610 876,6784 772,3110 91,3510 660,3662 564,1463 571,6870
  mid_11 317 325,6127 936,1946 96,5149 468,3472 790,1925 671,1420 551,5582 781,9285 708,7934 817,3587 63,5226 318,6210 274,9698 63,1244 265,7492 519,3609 528,8374 499,4644 329,7151 531,4077 627,5384 587,3437 894,9365 848,2908
  mid_12 194 248,681 33,9964 874,8349 883,9924 269,4829 921,3254 354,9699 888,9908 648,9163 347,8264 180,5371 384,3028 163,8085 80,577 403,7606 955,7374 304,1540 812,8067 832,4432 344,4625 714,3556 842,7004 80,4185 629,6268
  mid_13 332 473,4784 167,3966 189,5942 238,5063 40,3549 709,9415 488,404 367,152 648,4660 283,9059 428,8677 947,3868 468,7443 57,1356 741,2133 754,6593 456,3067 256,753 414,7409 547,8584 105,9141 30,8922 462,8855 500,9649
  mid_14 166 165,3906 285,5219 201,9131 990,8079 523,4502 473,4185 348,8604 122,3619 782,4166 806,3703 36,2260 253,7339 756,1389 334,8973 758,3540 334,1542 814,4264 533,2574 287,5913 145,2698 83,3019 835,915 876,8342 186,9894
  mid_15 938 941,9102 629,1683 295,688 824,5253 192,1417 463,4519 104,4890 203,9711 775,8110 641,2360 793,2233 252,8822 872,3940 626,5120 266,7445 832,431 319,3089 766,417 444,2856 278,7978 196,7349 16,6055 654,4053 414,8311
  cmd_00 184 808,2890 186,9880 54,3525 325,6597 674,4914 753,4385 643,1522 313,3770 47,9186 485,5015 244,4847 856,7479 186,2897 570,4961 813,7540 299,4775 629,849 858,5025 933,622 678,1124 628,9820 412,9296 521,6963 152,6201
  cmd_01 394 676,8894 232,8685 576,6776 711,7291 555,2989 261,6564 331,5492 923,2043 390,7134 146,1471 755,7105 258,3862 6,4212 558,416 823,5523 409,8707 313,3245 262,1109 697,830 251,2861 628,5777 357,1370 703,8179 270,4598
  cmd_02 788 614,6030 212,786 847,4268 501,3814 683,1792 543,5008 192,6501 290,9695 938,3304 543,4592 781,2629 168,5245 159,4559 496,1618 295,4283 157,6407 693,3594 230,2919 91,4753 532,2388 838,7621 799,4837 35,1747 911,9092
  cmd_03 986 229,3397 111,3227 514,6280 312,4184 15,5496 372,6881 102,1441 988,5400 952,4261 549,3797 597,2257 254,8148 567,3288 793,559 761,2748 27,9329 893,5141 236,6010 867,3754 253,8006 382,3306 847,6958 193,7596 612,3645
  cmd_04 37 791,6664 480,3799 436,298 435,8400 985,1081 505,3169 403,3073 744,34 248,8065 535,193 859,9020 962,4843 493,5149 316,8505 729,8272 387,3645 693,883 225,3581 783,8049 605,7226 513,6553 559,6589 146,6859 368,212
  cmd_05 714 539,5565 561,1754 786,5929 860,8355 891,6322 271,2506 910,866 223,866 579,4289 707,4237 183,6133 909,6122 239,9347 595,9073 834,2184 244,1739 911,2202 371,842 151,2861 402,4434 537,1030 641,8722 160,3947 332,7447
  cmd_06 877 533,4304 99,5746 784,4204 12,9063 288,8741 277,7618 540,7652 903,2467 375,2211 690,3407 23,1610 58,6299 508,3376 675,8665 691,9436 164,6025 62,9139 764,2978 902,9010 247,7890 796,7856 440,935 722,8145 713,3839
  cmd_07 525 592,5320 525,3605 400,7473 141,2783 178,3246 826,5449 4,9700 538,3277 564,7338 170,4778 537,7119 673,7739 570,7145 886,352 173,9544 441,6536 978,529 573,810 65,9928 709,1669 215,7899 195,9036 917,526 811,8744
  cmd_08 919 791,1969 19,5436 267,7858 287,1615 935,1917 370,7919 12,4563 588,7539 900,7308 193,2020 981,4239 380,7633 58,8061 711,537 439,1343 708,3442 382,3215 238,9591 149,3375 510,8423 765,1748 300,9928 656,8854 780,1630
  cmd_09 813 864,8029 201,620 156,8294 777,4236 154,4596 384,2407 872,5452 938,8714 382,2083 929,2350 982,7017 419,9352 831,5204 697,2946 622,6146 22,1714 437,2733 701,1066 106,2128 108,1253 825,3572 32,2965 844,6336 101,1050
  cmd_10 834 574,7890 769,286 128,2832 344,2145 721,2156 288,3673 145,843 400,2602 432,9073 32,1190 940,4000 695,8256 439,8329 645,9813 67,5803 251,5845 275,3086 48,5007 926,730 184,970 539,5100 318,7159 737,5575 904,772
  cmd_11 377 764,9852 260,3000 535,2680 198,396 548,7630 238,4254 430,7868 8,856 916,5590 635,6669 98,1243 639,5602 216,4255 353,1978 640,2491 612,7384 917,6204 598,5505 210,4224 948,4496 691,7498 258,7901 184,9409 422,6365
  cmd_12 204 39,5302 979,729 875,3855 72,1909 283,3924 982,7900 454,2291 637,1573 720,136 603,5458 293,9344 44,4339 386,6105 376,2590 934,1441 769,4212 94,7906 552,8291 481,5583 622,6343 169,4834 126,7297 436,9575 695,4341
  cmd_13 256 741,3949 981,756 163,546 786,4997 665,6873 509,4056 902,3473 955,925 713,4464 817,9502 852,9529 220,8443 42,5270 283,2184 429,1964 121,3741 546,2938 716,2974 620,1824 403,5306 277,115 971,8199 550,4473 740,2898
  cmd_14 523 882,141 648,8441 605,5036 892,9404 307,6713 592,9565 386,5417 253,4615 222,5520 416,6094 704,3468 143,5815 529,475 478,2428 562,5765 915,6483 94,1410 78,9096 432,8263 880,2525 983,3035 837,2759 466,1136 221,6004
  cmd_15 691 395,3155 512,1155 646,9135 511,3253 60,329 333,9211 202,6236 15,2271 572,6440 968,6025 240,1783 258,3270 398,4222 606,7553 834,6493 434,7925 38,2717 161,3175 366,9762 800,8721 900,5749 882,2417 713,773 881,597
  plugin_00 131 651,3014 186,827 15,5854 935,3455
  plugin_01 905 26,8295 898,2184 34,5628 767,4145
  plugin_02 310 427,2347 461,7270 168,2620 546,6987
  plugin_03 14 134,2975 506,2076 919,6833 382,411
  plugin_04 9 598,7518 211,4960 852,2750 288,8461
  plugin_05 742 792,5014 675,6806 191,5263 930,1658
  plugin_06 600 379,9069 677,3651 743,3452 633,7496
  plugin_07 455 897,3067 234,4505 27,1569 407,786
  plugin_08 374 584,1006 451,639 111,4191 352,3457
  plugin_09 377 877,166 357,3633 219,3209 192,5532
  plugin_10 241 400,982 683,1901 135,8328 638,6868
  plugin_11 335 375,7351 500,7563 817,8127 610,2772
  plugin_12 911 779,596 430,9714 901,8318 838,8943
  plugin_13 476 333,6072 446,2793 535,9076 550,3757
  plugin_14 509 424,761 362,4986 642,4033 827,7690
  plugin_15 251 825,3344 97,8170 976,6180 597,3558
  plugin_16 510 27,5254 257,3173 341,9610 532,3671
  plugin_17 18 407,666 525,9550 345,9099 558,5361
  plugin_18 992 356,8371 473,573 594,9756 192,1549
  plugin_19 212 67,4104 593,4361 394,9610 807,457
  plugin_20 824 103,8538 523,5957 742,6840 270,5789
  plugin_21 944 276,2395 512,8961 688,2087 629,8826
  plugin_22 156 944,5071 292,758 623,7129 376,8944
  plugin_23 774 634,6353 724,9344 649,7210 943,9034
  plugin_24 837 642,14 268,4641 494,4170 792,9210
  plugin_25 748 675,6308 165,3208 954,6481 422,7680
  plugin_26 59 912,4804 510,1580 538,4924 731,5997
  plugin_27 851 962,8477 570,4028 885,1396 594,1148
  plugin_28 33 134,4359 901,5177 420,1463 224,9253
  plugin_29 294 209,5565 106,8838 223,7911 800,3010
  plugin_30 72 507,822 210,1027 373,578 930,7222
  plugin_31 69 792,9184 67,7886 992,3470 166,1070
  plugin_32 176 71,3133 219,3017 592,3528 918,6476
  plugin_33 767 569,7692 415,627 819,8841 176,3200
  plugin_34 794 577,875 689,5579 97,4434 521,7573
  plugin_35 826 457,6662 233,7958 216,4249 640,8374
  plugin_36 175 677,6350 313,9442 829,2844 741,9494
  plugin_37 918 167,5044 34,692 780,8830 556,3125
  plugin_38 203 605,1353 660,7150 866,9132 228,9073
  plugin_39 5 995,8391 159,4011 727,7680 450,1454
  plugin_40 528 781,8622 56,9878 807,2751 682,6273
  plugin_41 295 354,4919 838,6554 511,1453 307,4662
  plugin_42 317 507,9813 838,9260 125,5241 830,8571
  plugin_43 337 354,7304 208,664 627,71 28,8083
  plugin_44 522 478,9076 926,4736 439,5476 653,2132
  plugin_45 979 664,1125 700,1670 379,3479 288,7952
  plugin_46 930 751,4721 617,6022 740,5171 217,3081
  plugin_47 220 881,3066 878,2675 216,7871 383,9767
  plugin_48 312 164,6558 686,5240 604,6276 120,1936
  plugin_49 431 938,116 27,3273 401,2798 694,7914
  plugin_50 126 42,3887 680,332 217,1280 866,6982
  plugin_51 422 710,3257 229,9499 845,2252 487,9188
  plugin_52 461 800,1269 166,5080 83,7088 699,9565
  plugin_53 801 414,4722 879,8566 185,2368 702,3583
  plugin_54 363 533,6073 264,1267 975,2286 562,1339
  plugin_55 256 619,5014 378,7510 740,2690 664,8308
  plugin_56 453 623,7149 103,2626 724,9033 43,2398
  plugin_57 488 807,9740 320,6678 476,8304 422,8558
  plugin_58 520 427,8218 935,3771 522,4416 182,6980
  plugin_59 618 956,1834 123,5151 388,3095 993,3662
  plugin_60 409 713,683 155,1077 857,2951 965,6049
  plugin_61 876 364,7054 291,9865 63,7424 448,378
  plugin_62 902 734,9057 40,259 718,836 623,1933
  plugin_63 42 109,8943 914,1834 913,8791 917,3994
  """

## One helper step of a module: fold `x * multiplier + offset`.
export type Step = {multiplier: Int, offset: Int}

## One generated module: its imports, salt and helper steps.
export type Node = {name: Str, imports: List[Str], salt: Int, steps: List[Step]}

## The seed, the helpers per module and per plugin, and the command and
## argument the entries run.
export type Spec = {seed: Int, helpers: Int, plugin_helpers: Int, command: Int, argument: Int}

## The generated closure, in drawing order.
export type Closure = {
  leaves: List[Node],
  intermediates: List[Node],
  commands: List[Node],
  plugins: List[Node],
}

type Drawn = {name: Str, salt: Int, steps: List[Step]}

type Evaluator = {graph: Closure, edited: Str}

## A validated specification. The defaults are the Python fixture's. A smaller
## `helpers` keeps the first helpers of each frozen module, so only the
## default equals the Python fixture's closure; more helpers than were frozen
## cannot be generated.
export pure spec(helpers = HELPERS, command = 5, argument = 12345) -> Result[Spec, Error] {
  guard helpers >= 1 else { fail "every node needs at least one helper" }
  guard helpers <= HELPERS else { fail f"the frozen closure has {HELPERS} helpers per node, not {helpers}" }
  guard command >= 0 and command < COMMANDS and argument >= 0 and argument < MODULUS else {
    fail "command or argument out of range"
  }

  Ok(Spec(seed: SEED, helpers:, plugin_helpers: PLUGIN_HELPERS, command:, argument:))
}

pure two_digits(value: Int) -> Str {
  f"{value:02}"
}

## The name of the command module the static entry runs.
export pure command_name(given: Spec) -> Str {
  f"cmd_{two_digits(given.command)}"
}

pure drawn() -> Result[List[Drawn], Error] {
  var rows: List[Drawn] = []
  for text in FROZEN.lines() {
    let fields = text.fields()
    let steps: List[Step] = collect {
      for pair in fields[2..] {
        let parts = pair.split(",")
        yield Step(multiplier: parts[0] as Int, offset: parts[1] as Int)
      }
    }

    rows += [Drawn(name: fields[0], salt: fields[1] as Int, steps:)]
  }

  Ok(rows)
}

pure pick(row: Drawn, name: Str, imports: List[Str], count: Int) -> Result[Node, Error] {
  guard row.name == name else { fail f"frozen data names {row.name} where {name} belongs" }
  guard count <= row.steps.len() else { fail f"{name} has {row.steps.len()} frozen helpers, not {count}" }
  Ok(Node(name:, imports:, salt: row.salt, steps: row.steps[..count]))
}

## The closure of a specification, from the frozen draws.
export pure closure(given: Spec) -> Result[Closure, Error] {
  guard given.seed == SEED and given.plugin_helpers == PLUGIN_HELPERS else {
    fail f"only seed {SEED} with {PLUGIN_HELPERS} plugin helpers is frozen"
  }

  let rows = drawn()?
  guard rows.len() == LEAVES + INTERMEDIATES + COMMANDS + PLUGINS else { fail "frozen data has the wrong node count" }
  let leaves: List[Node] = [pick(rows[index], f"leaf_{index}", [], given.helpers)? for index in range(LEAVES)]
  let intermediates: List[Node] = collect {
    for index in range(INTERMEDIATES) {
      let imports = [f"leaf_{index % LEAVES}", f"leaf_{(index + 1 + index / LEAVES) % LEAVES}"]
      yield pick(rows[LEAVES + index], f"mid_{two_digits(index)}", imports, given.helpers)?
    }
  }

  let commands: List[Node] = collect {
    for index in range(COMMANDS) {
      let imports = [f"mid_{two_digits(index)}", f"mid_{two_digits((index * 5 + 3) % INTERMEDIATES)}"]
      yield pick(rows[LEAVES + INTERMEDIATES + index], f"cmd_{two_digits(index)}", imports, given.helpers)?
    }
  }

  let plugins: List[Node] = collect {
    for index in range(PLUGINS) {
      let row = rows[LEAVES + INTERMEDIATES + COMMANDS + index]
      yield pick(row, f"plugin_{two_digits(index)}", [f"cmd_{two_digits(index % COMMANDS)}"], given.plugin_helpers)?
    }
  }

  for row in intermediates + commands {
    guard row.imports[0] != row.imports[1] else { fail f"{row.name} imports one node twice" }
  }

  Ok(Closure(leaves:, intermediates:, commands:, plugins:))
}

## The module of the closure with this name.
export pure find(graph: Closure, name: Str) -> Result[Node, Error] {
  for node in graph.leaves + graph.intermediates + graph.commands + graph.plugins {
    return Ok(node) when node.name == name
  }

  fail f"no module {name}"
}

## The leaf that the edited rows change: the first leaf of the first
## intermediate of the selected command.
export pure edited_leaf(given: Spec) -> Result[Str, Error] {
  let graph = closure(given)?
  let middle = find(graph, command_name(given))?.imports[0]
  Ok(find(graph, middle)?.imports[0])
}

pure step_source(index: Int, step: Step) -> Str {
  f"pure step_{index}(x: Int) -> Int {{\n"
    + f"  let folded = (x * {step.multiplier} + {step.offset}) % {MODULUS}\n"
    + f"  let parts = [folded % 97, folded / 97 % 89, {index}]\n"
    + "  let total = parts |> sum()\n"
    + "  if folded % 2 == 0 { folded / 2 + total } else { folded + total }\n"
    + "}\n"
}

pure chain_source(steps: List[Step]) -> Str {
  var lines = ["pure chain(x: Int) -> Int {", "  let v0 = step_0(x)"]
  for index in range(1, steps.len()) {
    lines += [f"  let v{index} = step_{index}(v{index - 1})"]
  }

  lines += [f"  v{steps.len() - 1}", "}"]
  lines.join("\n") + "\n"
}

pure body(node: Node) -> Str {
  let steps = [step_source(index, node.steps[index]) for index in range(node.steps.len())]
  steps.join("\n") + "\n" + chain_source(node.steps)
}

pure leaf_source(node: Node, revision: Int, salt: Int) -> Str {
  f"##! Generated leaf {node.name}.\n\n"
    + f"## Revision of this leaf.\nexport const REVISION = {revision}\n"
    + f"const SALT = {salt}\n\n"
    + "## One reading taken by a leaf.\nexport type Reading = {source: Str, value: Int}\n\n"
    + f"{body(node)}\n"
    + "## Read a value through this leaf.\n"
    + "export pure reading(x: Int) -> Reading {\n"
    + f"  Reading(source: \"{node.name}\", value: chain(x + SALT))\n"
    + "}\n"
}

pure intermediate_source(node: Node) -> Str {
  let left = node.imports[0]
  let right = node.imports[1]
  f"##! Generated intermediate {node.name}.\n\nuse {left}\nuse {right}\n\n"
    + f"## Revision of this intermediate.\nexport const REVISION = {left}.REVISION + {right}.REVISION\n"
    + f"const SALT = {node.salt}\n\n"
    + f"type Pair = {{left: {left}.Reading, right: {right}.Reading}}\n\n"
    + f"{body(node)}\n"
    + "## Combine two leaf readings.\n"
    + "export pure combine(x: Int) -> Int {\n"
    + f"  let pair = Pair(left: {left}.reading(x), right: {right}.reading(x + 1))\n"
    + f"  chain((pair.left.value * 7 + pair.right.value + SALT) % {MODULUS})\n"
    + "}\n"
}

pure command_source(node: Node) -> Str {
  let left = node.imports[0]
  let right = node.imports[1]
  f"##! Generated command {node.name}.\n\nuse {left}\nuse {right}\n\n"
    + f"## Revision of this command.\nexport const REVISION = {left}.REVISION + {right}.REVISION\n"
    + f"## Name of this command.\nexport const NAME = \"{node.name}\"\n"
    + f"const SALT = {node.salt}\n\n"
    + f"{body(node)}\n"
    + "## Run this command.\n"
    + "export pure execute(x: Int) -> Int {\n"
    + f"  chain(({left}.combine(x) + {right}.combine(x + 2) + SALT) % {MODULUS})\n"
    + "}\n"
}

pure plugin_source(node: Node) -> Str {
  let command = node.imports[0]
  f"##! Generated plugin {node.name}.\n\nuse {command}\n\n"
    + f"const SALT = {node.salt}\n\n"
    + f"{body(node)}\n"
    + f"## Name of this plugin.\nexport pure name() -> Str {{ \"{node.name}\" }}\n\n"
    + f"## Revision of this plugin.\nexport pure revision() -> Int {{ {command}.REVISION }}\n\n"
    + "## Value of this plugin.\n"
    + f"export pure value(x: Int) -> Int {{ chain(({command}.execute(x) + SALT) % {MODULUS}) }}\n"
}

pure static_entry(graph: Closure) -> Str {
  let uses = [f"use {node.name}\n" for node in graph.commands].join("")
  let branches = [f"if name == {node.name}.NAME {{\n"
    + f"  Outcome(command: name, input: input, result: {node.name}.execute(input), "
    + f"revision: {node.name}.REVISION)\n}}" for node in graph.commands].join(" else ")
  f"{uses}\n"
    + "type Outcome = {command: Str, input: Int, result: Int, revision: Int}\n\n"
    + "let name = args[0]\n"
    + "let input = args[1] as Int\n"
    + f"let outcome = {branches} else {{\n  Outcome(command: name, input: input, result: -1, revision: -1)\n}}\n"
    + "print (json.encode(outcome)?)\n"
    + "exit 4 unless outcome.revision > 0\n"
}

pure dynamic_entry(graph: Closure) -> Str {
  let uses = [f"use {node.name}\n" for node in graph.commands].join("")
  let revision = [f"{node.name}.REVISION" for node in graph.commands].join(" + ")
  f"{uses}\n"
    + "type Plugin = module {\n"
    + "  export pure name() -> Str\n"
    + "  export pure revision() -> Int\n"
    + "  export pure value(x: Int) -> Int\n"
    + "}\n"
    + "type Row = {plugin: Str, result: Int, revision: Int}\n"
    + "type Summary = {plugins: Int, static_revision: Int, total: Int}\n\n"
    + "let input = args[0] as Int\n"
    + "let here = process.script_path()?.parent()\n"
    + "var total = 0\n"
    + "var loaded = 0\n"
    + f"for index in range({graph.plugins.len()}) {{\n"
    + r"""  let suffix = if index < 10 { f"0{index}" } else { f"{index}" }"""
    + "\n"
    + r"""  let plugin = module.load(fp"{here}/plugin_{suffix}.xsh")?.require(Plugin)?"""
    + "\n"
    + "  let row = Row(plugin: plugin.name(), result: plugin.value(input), revision: plugin.revision())\n"
    + "  print (json.encode(row)?)\n"
    + f"  total = (total + row.result) % {MODULUS}\n"
    + "  loaded += 1\n"
    + "}\n"
    + f"print (json.encode(Summary(plugins: loaded, static_revision: {revision}, total: total))?)\n"
}

## Writes the closure and both entries under `root` (created if missing),
## then applies `edit` to the edited leaf.
export proc generate(root: Path, given: Spec, edit = "none") -> Result[Unit, Error] {
  let graph = closure(given)?
  root.mkdir() unless root.exists()
  for node in graph.leaves {
    fp"{root}/{node.name}.xsh".write(leaf_source(node, 1, node.salt))
  }

  for node in graph.intermediates {
    fp"{root}/{node.name}.xsh".write(intermediate_source(node))
  }

  for node in graph.commands {
    fp"{root}/{node.name}.xsh".write(command_source(node))
  }

  for node in graph.plugins {
    fp"{root}/{node.name}.xsh".write(plugin_source(node))
  }

  fp"{root}/{STATIC_ENTRY}".write(static_entry(graph))
  fp"{root}/{DYNAMIC_ENTRY}".write(dynamic_entry(graph))
  apply_edit(root, given, edit)
}

## Rewrites the edited leaf under `root`: unchanged (`none`), with revision 2
## and its salt plus one (`value`), or with a trailing comment (`comment`).
export proc apply_edit(root: Path, given: Spec, edit: Str) -> Result[Unit, Error] {
  guard edit in EDITS else { fail f"unknown edit {edit}" }
  let leaf = find(closure(given)?, edited_leaf(given)?)?
  var text = leaf_source(leaf, 1, leaf.salt)
  if edit == "value" {
    text = leaf_source(leaf, 2, leaf.salt + 1)
  } else if edit == "comment" {
    text += "# An edit that changes no behavior.\n"
  }

  fp"{root}/{leaf.name}.xsh".write(text)
}

pure chain(node: Node, x: Int) -> Int {
  var value = x
  for index in range(node.steps.len()) {
    let step = node.steps[index]
    let folded = (value * step.multiplier + step.offset) % MODULUS
    let total = folded % 97 + folded / 97 % 89 + index
    value = if folded % 2 == 0 { folded / 2 + total } else { folded + total }
  }

  value
}

pure evaluator(given: Spec, edit: Str) -> Result[Evaluator, Error] {
  guard edit in EDITS else { fail f"unknown edit {edit}" }
  let edited = if edit == "value" { edited_leaf(given)? } else { "" }
  Ok(Evaluator(graph: closure(given)?, edited:))
}

pure leaf_revision(state: Evaluator, name: Str) -> Int {
  if name == state.edited { 2 } else { 1 }
}

pure middle_revision(state: Evaluator, name: Str) -> Result[Int, Error] {
  let node = find(state.graph, name)?
  Ok(leaf_revision(state, node.imports[0]) + leaf_revision(state, node.imports[1]))
}

pure command_revision(state: Evaluator, name: Str) -> Result[Int, Error] {
  let node = find(state.graph, name)?
  Ok(middle_revision(state, node.imports[0])? + middle_revision(state, node.imports[1])?)
}

pure leaf_value(state: Evaluator, name: Str, x: Int) -> Result[Int, Error] {
  let node = find(state.graph, name)?
  let bump = if name == state.edited { 1 } else { 0 }
  Ok(chain(node, x + node.salt + bump))
}

pure middle_value(state: Evaluator, name: Str, x: Int) -> Result[Int, Error] {
  let node = find(state.graph, name)?
  let left = leaf_value(state, node.imports[0], x)?
  let right = leaf_value(state, node.imports[1], x + 1)?
  Ok(chain(node, (left * 7 + right + node.salt) % MODULUS))
}

pure command_value(state: Evaluator, name: Str, x: Int) -> Result[Int, Error] {
  let node = find(state.graph, name)?
  let left = middle_value(state, node.imports[0], x)?
  let right = middle_value(state, node.imports[1], x + 2)?
  Ok(chain(node, (left + right + node.salt) % MODULUS))
}

pure line(value: Any) -> Result[Str, Error] {
  Ok(json.encode(value)? + "\n")
}

## The exact stdout of the static entry: one compact JSON record with sorted
## keys.
export pure static_expected(given: Spec, edit = "none") -> Result[Bytes, Error] {
  let state = evaluator(given, edit)?
  let name = command_name(given)
  let text = line({
    command: name,
    input: given.argument,
    result: command_value(state, name, given.argument)?,
    revision: command_revision(state, name)?,
  })?
  Ok(bytes.from_text(text))
}

## The exact stdout of the dynamic entry: one record per plugin, then the
## aggregate.
export pure dynamic_expected(given: Spec, edit = "none") -> Result[Bytes, Error] {
  let state = evaluator(given, edit)?
  var output = ""
  var total = 0
  for node in state.graph.plugins {
    let command = node.imports[0]
    let result = chain(node, (command_value(state, command, given.argument)? + node.salt) % MODULUS)
    total = (total + result) % MODULUS
    output += line({plugin: node.name, result, revision: command_revision(state, command)?})?
  }

  var static_revision = 0
  for node in state.graph.commands {
    static_revision += command_revision(state, node.name)?
  }

  output += line({plugins: state.graph.plugins.len(), static_revision, total})?
  Ok(bytes.from_text(output))
}

## The arguments of the static entry.
export pure static_arguments(given: Spec) -> List[Str] {
  [command_name(given), f"{given.argument}"]
}

## The arguments of the dynamic entry.
export pure dynamic_arguments(given: Spec) -> List[Str] {
  [f"{given.argument}"]
}
