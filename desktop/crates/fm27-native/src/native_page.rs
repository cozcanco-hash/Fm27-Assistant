//! Opt-in native-page proof, rendered by FM's existing Unity UI Toolkit panel.
//! No NSWindow, NSPanel, web view, game setter, or arbitrary invocation endpoint.
//! The MenuBody host and SIButton inheritance were observed on the pinned build.
use crate::runtime::MainRuntime;
use crate::workspace::{Navigation, Screen};
#[path = "finance_page.rs"]
mod finance_page;
#[path = "page_design.rs"]
mod page_design;
#[path = "staff_page.rs"]
mod staff_page;
#[path = "tactic_file_page.rs"]
mod tactic_file_page;
use finance_page::{FinanceKind, FinanceWorkspace};
use page_design::{RAIL, RAISED, SURFACE, TEXT};
use serde_json::{json, Value};
use staff_page::{PendingStaff, StaffReadKind, StaffWorkspace};
use std::{
    cell::RefCell,
    collections::{HashMap, HashSet},
    ffi::c_void,
    panic::{catch_unwind, AssertUnwindSafe},
    path::{Path, PathBuf},
    ptr,
    sync::{
        atomic::{AtomicBool, AtomicUsize, Ordering},
        mpsc::{self, Receiver},
        Mutex,
    },
    time::{Duration, Instant},
};

type P = *mut c_void;
type Result<T> = std::result::Result<T, String>;
const UI_IMAGE: &str = "UnityEngine.UIElementsModule.dll";
const ELEMENT: &str = "UnityEngine.UIElements.VisualElement";
const PAGE_NAME: &str = "FM27AssistantNativePage";
const MAX_PLAYERS: usize = 500;
static STARTED: AtomicBool = AtomicBool::new(false);
static OPEN: AtomicBool = AtomicBool::new(false);
static CLOSE: AtomicBool = AtomicBool::new(false);
static LOAD: AtomicBool = AtomicBool::new(false);
static EVENT: AtomicUsize = AtomicUsize::new(0);
macro_rules! callbacks {
    ($($name:ident = $number:expr),* $(,)?) => {
        $(extern "C" fn $name() { let _ = EVENT.compare_exchange(0, $number, Ordering::AcqRel, Ordering::Acquire); })*
        fn callback(number: usize) -> Result<usize> {
            match number { $($number => Ok($name as *const () as usize),)* _ => Err("Unknown Assistant action".into()) }
        }
    }
}
callbacks!(
    workspace_tools = 2600,
    ai_mode_chat = 2601,
    ai_mode_tactics = 2602,
    ai_mode_edits = 2603,
    ai_options = 2604,
    tactic_file_options = 1623,
    tactic_file_previous = 1624,
    tactic_file_next = 1625,
    finance_sponsorships = 2500,
    finance_debts = 2501,
    finance_overview = 2502,
    finance_refresh = 2503,
    finance_previous = 2504,
    finance_next = 2505,
    finance_first = 2506,
    staff_row_0 = 2400,
    staff_row_1 = 2401,
    staff_row_2 = 2402,
    staff_row_3 = 2403,
    staff_row_4 = 2404,
    staff_row_5 = 2405,
    staff_row_6 = 2406,
    staff_row_7 = 2407,
    staff_row_8 = 2408,
    staff_row_9 = 2409,
    staff_row_10 = 2410,
    staff_row_11 = 2411,
    staff_row_12 = 2412,
    staff_row_13 = 2413,
    staff_row_14 = 2414,
    staff_row_15 = 2415,
    staff_row_16 = 2416,
    staff_row_17 = 2417,
    staff_row_18 = 2418,
    staff_row_19 = 2419,
    staff_row_20 = 2420,
    staff_row_21 = 2421,
    staff_row_22 = 2422,
    staff_row_23 = 2423,
    staff_row_24 = 2424,
    staff_undo_0 = 2430,
    staff_undo_1 = 2431,
    staff_undo_2 = 2432,
    staff_undo_3 = 2433,
    staff_undo_4 = 2434,
    staff_undo_5 = 2435,
    staff_undo_6 = 2436,
    staff_undo_7 = 2437,
    staff_undo_8 = 2438,
    staff_undo_9 = 2439,
    staff_inspect_ca = 2320,
    staff_inspect_pa = 2321,
    staff_apply = 2322,
    staff_journal = 2323,
    staff_status = 2324,
    staff_profile = 2325,
    staff_history_previous = 2326,
    staff_history_next = 2327,
    staff_inspect_current_reputation = 2328,
    staff_inspect_home_reputation = 2329,
    staff_inspect_world_reputation = 2330,
    staff_inspect_coaching_attacking = 2331,
    staff_inspect_coaching_defending = 2332,
    staff_inspect_coaching_fitness = 2333,
    staff_inspect_judging_ability = 2334,
    staff_inspect_judging_potential = 2335,
    staff_inspect_analysing_data = 2336,
    staff_inspect_coaching_goalkeeping = 2337,
    staff_inspect_judging_staff_ability = 2338,
    staff_inspect_motivating = 2339,
    staff_inspect_people_management = 2340,
    staff_inspect_coaching_possession = 2341,
    staff_inspect_coaching_set_pieces = 2342,
    staff_inspect_coaching_tactical = 2343,
    staff_inspect_coaching_technical = 2344,
    staff_inspect_determination = 2345,
    staff_open = 2300,
    staff_refresh = 2301,
    staff_previous = 2302,
    staff_next = 2303,
    staff_search = 2304,
    staff_clear = 2305,
    normal_tactic_preview = 1600,
    normal_tactic_apply = 1601,
    normal_tactic_status = 1602,
    normal_tactic_journal = 1603,
    normal_tactic_undo = 1604,
    normal_tactic_previous = 1605,
    normal_tactic_next = 1606,
    normal_tactic_open = 1607,
    normal_tactic_undo0 = 1610,
    normal_tactic_undo1 = 1611,
    normal_tactic_undo2 = 1612,
    normal_tactic_undo3 = 1613,
    normal_tactic_undo4 = 1614,
    normal_tactic_undo5 = 1615,
    normal_tactic_undo6 = 1616,
    normal_tactic_undo7 = 1617,
    normal_tactic_undo8 = 1618,
    normal_tactic_undo9 = 1619,
    pm_template_0 = 1700,
    pm_inspect_0 = 1800,
    pm_template_1 = 1701,
    pm_inspect_1 = 1801,
    pm_template_2 = 1702,
    pm_inspect_2 = 1802,
    pm_template_3 = 1703,
    pm_inspect_3 = 1803,
    pm_template_4 = 1704,
    pm_inspect_4 = 1804,
    pm_template_5 = 1705,
    pm_inspect_5 = 1805,
    pm_template_6 = 1706,
    pm_inspect_6 = 1806,
    pm_template_7 = 1707,
    pm_inspect_7 = 1807,
    pm_template_8 = 1708,
    pm_inspect_8 = 1808,
    pm_template_9 = 1709,
    pm_inspect_9 = 1809,
    pm_template_10 = 1710,
    pm_inspect_10 = 1810,
    pm_template_11 = 1711,
    pm_inspect_11 = 1811,
    pm_template_12 = 1712,
    pm_inspect_12 = 1812,
    pm_template_13 = 1713,
    pm_inspect_13 = 1813,
    pm_template_14 = 1714,
    pm_inspect_14 = 1814,
    pm_template_15 = 1715,
    pm_inspect_15 = 1815,
    pm_template_16 = 1716,
    pm_inspect_16 = 1816,
    pm_template_17 = 1717,
    pm_inspect_17 = 1817,
    pm_template_18 = 1718,
    pm_inspect_18 = 1818,
    pm_template_19 = 1719,
    pm_inspect_19 = 1819,
    pm_template_20 = 1720,
    pm_inspect_20 = 1820,
    pm_template_21 = 1721,
    pm_inspect_21 = 1821,
    pm_template_22 = 1722,
    pm_inspect_22 = 1822,
    pm_template_23 = 1723,
    pm_inspect_23 = 1823,
    pm_template_24 = 1724,
    pm_inspect_24 = 1824,
    pm_template_25 = 1725,
    pm_inspect_25 = 1825,
    pm_template_26 = 1726,
    pm_inspect_26 = 1826,
    pm_template_27 = 1727,
    pm_inspect_27 = 1827,
    pm_template_28 = 1728,
    pm_inspect_28 = 1828,
    pm_template_29 = 1729,
    pm_inspect_29 = 1829,
    pm_template_30 = 1730,
    pm_inspect_30 = 1830,
    pm_template_31 = 1731,
    pm_inspect_31 = 1831,
    pm_template_32 = 1732,
    pm_inspect_32 = 1832,
    pm_template_33 = 1733,
    pm_inspect_33 = 1833,
    pm_template_34 = 1734,
    pm_inspect_34 = 1834,
    pm_template_35 = 1735,
    pm_inspect_35 = 1835,
    pm_template_36 = 1736,
    pm_inspect_36 = 1836,
    pm_template_37 = 1737,
    pm_inspect_37 = 1837,
    pm_template_38 = 1738,
    pm_inspect_38 = 1838,
    pm_template_39 = 1739,
    pm_inspect_39 = 1839,
    pm_template_40 = 1740,
    pm_inspect_40 = 1840,
    pm_template_41 = 1741,
    pm_inspect_41 = 1841,
    pm_template_42 = 1742,
    pm_inspect_42 = 1842,
    pm_template_43 = 1743,
    pm_inspect_43 = 1843,
    pm_template_44 = 1744,
    pm_inspect_44 = 1844,
    pm_template_45 = 1745,
    pm_inspect_45 = 1845,
    pm_template_46 = 1746,
    pm_inspect_46 = 1846,
    pm_template_47 = 1747,
    pm_inspect_47 = 1847,
    pm_template_48 = 1748,
    pm_inspect_48 = 1848,
    pm_template_49 = 1749,
    pm_inspect_49 = 1849,
    pm_template_50 = 1750,
    pm_inspect_50 = 1850,
    pm_template_51 = 1751,
    pm_inspect_51 = 1851,
    pm_template_52 = 1752,
    pm_inspect_52 = 1852,
    pm_template_53 = 1753,
    pm_inspect_53 = 1853,
    pm_template_54 = 1754,
    pm_inspect_54 = 1854,
    pm_template_55 = 1755,
    pm_inspect_55 = 1855,
    pm_template_56 = 1756,
    pm_inspect_56 = 1856,
    pm_template_57 = 1757,
    pm_inspect_57 = 1857,
    pm_template_58 = 1758,
    pm_inspect_58 = 1858,
    pm_template_59 = 1759,
    pm_inspect_59 = 1859,
    pm_template_60 = 1760,
    pm_inspect_60 = 1860,
    pm_picker = 1770,
    pm_previous = 1771,
    pm_next = 1772,
    pm_template_previous = 1773,
    pm_template_next = 1774,
    boolean_off = 1870,
    boolean_on = 1871,
    template_boolean_off = 1872,
    template_boolean_on = 1873,
    trait_filter_0_0 = 2000,
    trait_filter_0_1 = 2001,
    trait_filter_0_2 = 2002,
    trait_filter_1_0 = 2003,
    trait_filter_1_1 = 2004,
    trait_filter_1_2 = 2005,
    trait_filter_2_0 = 2006,
    trait_filter_2_1 = 2007,
    trait_filter_2_2 = 2008,
    trait_filter_3_0 = 2009,
    trait_filter_3_1 = 2010,
    trait_filter_3_2 = 2011,
    trait_filter_4_0 = 2012,
    trait_filter_4_1 = 2013,
    trait_filter_4_2 = 2014,
    trait_filter_5_0 = 2015,
    trait_filter_5_1 = 2016,
    trait_filter_5_2 = 2017,
    trait_filter_6_0 = 2018,
    trait_filter_6_1 = 2019,
    trait_filter_6_2 = 2020,
    trait_filter_7_0 = 2021,
    trait_filter_7_1 = 2022,
    trait_filter_7_2 = 2023,
    trait_filter_8_0 = 2024,
    trait_filter_8_1 = 2025,
    trait_filter_8_2 = 2026,
    trait_filter_9_0 = 2027,
    trait_filter_9_1 = 2028,
    trait_filter_9_2 = 2029,
    trait_filter_10_0 = 2030,
    trait_filter_10_1 = 2031,
    trait_filter_10_2 = 2032,
    trait_filter_11_0 = 2033,
    trait_filter_11_1 = 2034,
    trait_filter_11_2 = 2035,
    trait_filter_12_0 = 2036,
    trait_filter_12_1 = 2037,
    trait_filter_12_2 = 2038,
    trait_filter_13_0 = 2039,
    trait_filter_13_1 = 2040,
    trait_filter_13_2 = 2041,
    trait_filter_14_0 = 2042,
    trait_filter_14_1 = 2043,
    trait_filter_14_2 = 2044,
    trait_filter_15_0 = 2045,
    trait_filter_15_1 = 2046,
    trait_filter_15_2 = 2047,
    trait_filter_16_0 = 2048,
    trait_filter_16_1 = 2049,
    trait_filter_16_2 = 2050,
    trait_filter_17_0 = 2051,
    trait_filter_17_1 = 2052,
    trait_filter_17_2 = 2053,
    trait_filter_18_0 = 2054,
    trait_filter_18_1 = 2055,
    trait_filter_18_2 = 2056,
    trait_filter_19_0 = 2057,
    trait_filter_19_1 = 2058,
    trait_filter_19_2 = 2059,
    trait_filter_20_0 = 2060,
    trait_filter_20_1 = 2061,
    trait_filter_20_2 = 2062,
    trait_filter_21_0 = 2063,
    trait_filter_21_1 = 2064,
    trait_filter_21_2 = 2065,
    trait_filter_22_0 = 2066,
    trait_filter_22_1 = 2067,
    trait_filter_22_2 = 2068,
    trait_filter_23_0 = 2069,
    trait_filter_23_1 = 2070,
    trait_filter_23_2 = 2071,
    trait_filter_24_0 = 2072,
    trait_filter_24_1 = 2073,
    trait_filter_24_2 = 2074,
    trait_filter_25_0 = 2075,
    trait_filter_25_1 = 2076,
    trait_filter_25_2 = 2077,
    trait_filter_26_0 = 2078,
    trait_filter_26_1 = 2079,
    trait_filter_26_2 = 2080,
    trait_filter_27_0 = 2081,
    trait_filter_27_1 = 2082,
    trait_filter_27_2 = 2083,
    trait_filter_28_0 = 2084,
    trait_filter_28_1 = 2085,
    trait_filter_28_2 = 2086,
    trait_filter_29_0 = 2087,
    trait_filter_29_1 = 2088,
    trait_filter_29_2 = 2089,
    trait_filter_30_0 = 2090,
    trait_filter_30_1 = 2091,
    trait_filter_30_2 = 2092,
    trait_filter_31_0 = 2093,
    trait_filter_31_1 = 2094,
    trait_filter_31_2 = 2095,
    trait_filter_32_0 = 2096,
    trait_filter_32_1 = 2097,
    trait_filter_32_2 = 2098,
    trait_filter_33_0 = 2099,
    trait_filter_33_1 = 2100,
    trait_filter_33_2 = 2101,
    trait_filter_34_0 = 2102,
    trait_filter_34_1 = 2103,
    trait_filter_34_2 = 2104,
    trait_filter_35_0 = 2105,
    trait_filter_35_1 = 2106,
    trait_filter_35_2 = 2107,
    trait_filter_36_0 = 2108,
    trait_filter_36_1 = 2109,
    trait_filter_36_2 = 2110,
    trait_filter_37_0 = 2111,
    trait_filter_37_1 = 2112,
    trait_filter_37_2 = 2113,
    trait_filter_38_0 = 2114,
    trait_filter_38_1 = 2115,
    trait_filter_38_2 = 2116,
    trait_filter_39_0 = 2117,
    trait_filter_39_1 = 2118,
    trait_filter_39_2 = 2119,
    trait_filter_40_0 = 2120,
    trait_filter_40_1 = 2121,
    trait_filter_40_2 = 2122,
    trait_filter_41_0 = 2123,
    trait_filter_41_1 = 2124,
    trait_filter_41_2 = 2125,
    trait_filter_42_0 = 2126,
    trait_filter_42_1 = 2127,
    trait_filter_42_2 = 2128,
    trait_filter_43_0 = 2129,
    trait_filter_43_1 = 2130,
    trait_filter_43_2 = 2131,
    trait_filter_44_0 = 2132,
    trait_filter_44_1 = 2133,
    trait_filter_44_2 = 2134,
    trait_filter_45_0 = 2135,
    trait_filter_45_1 = 2136,
    trait_filter_45_2 = 2137,
    trait_filter_46_0 = 2138,
    trait_filter_46_1 = 2139,
    trait_filter_46_2 = 2140,
    trait_filter_47_0 = 2141,
    trait_filter_47_1 = 2142,
    trait_filter_47_2 = 2143,
    trait_filter_48_0 = 2144,
    trait_filter_48_1 = 2145,
    trait_filter_48_2 = 2146,
    trait_filter_49_0 = 2147,
    trait_filter_49_1 = 2148,
    trait_filter_49_2 = 2149,
    trait_filter_50_0 = 2150,
    trait_filter_50_1 = 2151,
    trait_filter_50_2 = 2152,
    trait_filter_51_0 = 2153,
    trait_filter_51_1 = 2154,
    trait_filter_51_2 = 2155,
    trait_filter_52_0 = 2156,
    trait_filter_52_1 = 2157,
    trait_filter_52_2 = 2158,
    trait_filter_53_0 = 2159,
    trait_filter_53_1 = 2160,
    trait_filter_53_2 = 2161,
    trait_filter_54_0 = 2162,
    trait_filter_54_1 = 2163,
    trait_filter_54_2 = 2164,
    trait_filter_55_0 = 2165,
    trait_filter_55_1 = 2166,
    trait_filter_55_2 = 2167,
    trait_filter_56_0 = 2168,
    trait_filter_56_1 = 2169,
    trait_filter_56_2 = 2170,
    trait_filter_57_0 = 2171,
    trait_filter_57_1 = 2172,
    trait_filter_57_2 = 2173,
    trait_filter_58_0 = 2174,
    trait_filter_58_1 = 2175,
    trait_filter_58_2 = 2176,
    trait_filter_59_0 = 2177,
    trait_filter_59_1 = 2178,
    trait_filter_59_2 = 2179,
    trait_filter_60_0 = 2180,
    trait_filter_60_1 = 2181,
    trait_filter_60_2 = 2182,
    trait_filter_open = 1900,
    trait_filter_previous = 1901,
    trait_filter_next = 1902,
    trait_filter_clear = 1903,
    home = 1,
    squad = 2,
    club = 3,
    analysis = 4,
    chat = 5,
    settings = 6,
    back = 7,
    toggle_editor = 8,
    toggle_hidden = 9,
    send_chat = 10,
    refresh_chat = 11,
    next_page = 12,
    previous_page = 13,
    editor = 14,
    save_edit = 15,
    undo_edit = 16,
    history = 17,
    retry_refresh = 18,
    help_page = 19,
    ratings_page = 900,
    ratings_read = 901,
    ratings_restore_draft = 902,
    ratings_save_role = 903,
    ratings_reset_role = 904,
    ratings_weights_previous = 905,
    ratings_weights_next = 906,
    ratings_roles_previous = 907,
    ratings_roles_next = 908,
    ratings_save_criteria = 909,
    ratings_reset_all = 910,
    ratings_reproject = 911,
    ratings_role0 = 920,
    ratings_role1 = 921,
    ratings_role2 = 922,
    ratings_role3 = 923,
    ratings_role4 = 924,
    ratings_role5 = 925,
    ratings_role6 = 926,
    ratings_role7 = 927,
    quick_form = 930,
    quick_mode = 931,
    quick_run = 932,
    quick_tools_read = 933,
    quick_history_clear = 934,
    quick_history_previous = 935,
    quick_history_next = 936,
    quick_history0 = 940,
    quick_history1 = 941,
    quick_history2 = 942,
    quick_history3 = 943,
    quick_history4 = 944,
    quick_history5 = 945,
    quick_history6 = 946,
    quick_history7 = 947,
    quick_example0 = 950,
    quick_example1 = 951,
    quick_example2 = 952,
    quick_example3 = 953,
    quick_example4 = 954,
    quick_example5 = 955,
    quick_example6 = 956,
    quick_example7 = 957,
    conversation_json = 960,
    csv_controls = 970,
    csv_options_read = 971,
    csv_columns_previous = 972,
    csv_columns_next = 973,
    csv_public_columns = 974,
    csv_columns_clear = 975,
    csv_target_next = 976,
    csv_selected_export = 977,
    csv_column0 = 980,
    csv_column1 = 981,
    csv_column2 = 982,
    csv_column3 = 983,
    csv_column4 = 984,
    csv_column5 = 985,
    csv_column6 = 986,
    csv_column7 = 987,
    list_members_tab = 1200,
    list_manage_tab = 1201,
    list_import_tab = 1202,
    list_rename = 1203,
    list_duplicate = 1204,
    list_json_preview = 1205,
    list_import_confirm = 1206,
    list_json_import = 1207,
    list_json_clear = 1208,
    list_json_export = 1209,
    list_preview_previous = 1210,
    list_preview_next = 1211,
    list_file_tab = 1212,
    list_file_preview = 1213,
    list_file_refresh = 1214,
    list_files_previous = 1215,
    list_files_next = 1216,
    list_file0 = 1220,
    list_file1 = 1221,
    list_file2 = 1222,
    list_file3 = 1223,
    list_file4 = 1224,
    list_file5 = 1225,
    list_file6 = 1226,
    list_file7 = 1227,
    report_analysis_tab = 1500,
    report_tasks_tab = 1501,
    report_refresh = 1502,
    report_new = 1503,
    report_kind = 1504,
    report_interval = 1505,
    report_enabled = 1506,
    report_save = 1507,
    report_run = 1508,
    report_delete = 1509,
    report_previous = 1510,
    report_next = 1511,
    report_restore_draft = 1513,
    report_recover = 1514,
    report_task0 = 1520,
    report_task1 = 1521,
    report_task2 = 1522,
    report_task3 = 1523,
    report_task4 = 1524,
    report_task5 = 1525,
    report_task6 = 1526,
    report_task7 = 1527,
    report_task8 = 1528,
    report_task9 = 1529,
    report_task10 = 1530,
    report_task11 = 1531,
    report_task12 = 1532,
    report_task13 = 1533,
    report_task14 = 1534,
    report_task15 = 1535,
    report_result0 = 1540,
    report_result1 = 1541,
    report_result2 = 1542,
    report_result3 = 1543,
    report_result4 = 1544,
    report_result5 = 1545,
    report_result6 = 1546,
    report_result7 = 1547,
    report_result8 = 1548,
    report_result9 = 1549,
    appearance_read = 1300,
    appearance_scale = 1301,
    appearance_density = 1302,
    appearance_contrast = 1303,
    appearance_save = 1304,
    appearance_reset = 1305,
    appearance_restore_draft = 1306,
    player_morale = 263,
    copy_player_name = 97,
    copy_player_id = 98,
    player_weekly_wage = 297,
    player_contract_end = 298,
    player_match_sharpness = 299,
    condition = 20,
    ca = 21,
    pa = 22,
    keep_history = 23,
    balance = 24,
    transfer = 25,
    wage = 26,
    add_draft = 27,
    draft_cart = 28,
    save_cart = 29,
    batch_status = 30,
    cancel_batch = 31,
    clear_cart = 32,
    ai_stop = 33,
    ai_model_next = 34,
    ai_model_apply = 35,
    ai_models = 36,
    ai_previous = 37,
    ai_next = 38,
    ai_latest = 39,
    remove_draft0 = 40,
    remove_draft1 = 41,
    remove_draft2 = 42,
    remove_draft3 = 43,
    remove_draft4 = 44,
    remove_draft5 = 45,
    remove_draft6 = 46,
    remove_draft7 = 47,
    remove_draft8 = 48,
    remove_draft9 = 49,
    remove_draft10 = 50,
    remove_draft11 = 51,
    remove_draft12 = 52,
    remove_draft13 = 53,
    remove_draft14 = 54,
    remove_draft15 = 55,
    favourite_toggle = 58,
    favourites_page = 59,
    workspace_tool800 = 800,
    workspace_tool801 = 801,
    workspace_tool802 = 802,
    workspace_tool803 = 803,
    workspace_tool804 = 804,
    workspace_tool805 = 805,
    workspace_tool806 = 806,
    workspace_tool807 = 807,
    workspace_tool808 = 808,
    workspace_tool820 = 820,
    workspace_tool821 = 821,
    workspace_tool822 = 822,
    workspace_tool823 = 823,
    workspace_tool824 = 824,
    workspace_tool825 = 825,
    workspace_tool826 = 826,
    workspace_tool827 = 827,
    workspace_tool1100 = 1100,
    workspace_tool1101 = 1101,
    workspace_tool1102 = 1102,
    workspace_tool1103 = 1103,
    workspace_tool1104 = 1104,
    workspace_tool1105 = 1105,
    workspace_tool1106 = 1106,
    workspace_tool1107 = 1107,
    workspace_tool1108 = 1108,
    workspace_tool1109 = 1109,
    workspace_tool1110 = 1110,
    workspace_tool1111 = 1111,
    workspace_tool1112 = 1112,
    workspace_tool1113 = 1113,
    workspace_tool1114 = 1114,
    workspace_tool1115 = 1115,
    workspace_tool1116 = 1116,
    workspace_tool1117 = 1117,
    workspace_tool1118 = 1118,
    workspace_tool1119 = 1119,
    workspace_tool1120 = 1120,
    workspace_tool1121 = 1121,
    workspace_tool1122 = 1122,
    workspace_tool1123 = 1123,
    workspace_tool1124 = 1124,
    workspace_tool1125 = 1125,
    workspace_tool1126 = 1126,
    workspace_tool1127 = 1127,
    workspace_tool1128 = 1128,
    workspace_tool1129 = 1129,
    workspace_tool1130 = 1130,
    workspace_tool1131 = 1131,
    workspace_tool1132 = 1132,
    workspace_tool1133 = 1133,
    workspace_tool1134 = 1134,
    workspace_tool1135 = 1135,
    workspace_tool1136 = 1136,
    workspace_tool1137 = 1137,
    workspace_tool1138 = 1138,
    workspace_tool1139 = 1139,
    workspace_tool1140 = 1140,
    workspace_tool1141 = 1141,
    workspace_tool1142 = 1142,
    workspace_tool1143 = 1143,
    workspace_tool1144 = 1144,
    workspace_tool1145 = 1145,
    workspace_tool1146 = 1146,
    workspace_tool1147 = 1147,
    workspace_tool1148 = 1148,
    workspace_tool1149 = 1149,
    ai_tactic_mode = 56,
    ai_tactic_review = 57,
    tactic_file_prepare = 1620,
    tactic_file_save = 1621,
    tactic_file_refresh = 1622,
    ai_edit_review = 1400,
    ai_edit_open = 1401,
    ai_edit_stage = 1402,
    ai_edit_clear = 1403,
    template_ai_review = 535,
    template_discard_remaining = 527,
    scout = 60,
    scout_search = 61,
    scout_reset = 62,
    scout_position = 63,
    scout_foot = 64,
    scout_role = 65,
    scout_sort = 66,
    scout_descending = 67,
    scout_available = 68,
    scout_attribute = 69,
    scout_hidden_attribute = 70,
    scout_add_rule = 71,
    scout_clear_rules = 72,
    shortlists = 73,
    compare_toggle = 74,
    compare_open = 75,
    compare_clear = 76,
    development = 77,
    development_attribute = 78,
    export_csv = 79,
    shortlist_create = 80,
    shortlist_next = 81,
    shortlist_browse = 82,
    shortlist_member = 83,
    shortlist_delete = 84,
    scout_next = 85,
    scout_previous = 86,
    compare_refresh = 87,
    compare_remove0 = 88,
    compare_remove1 = 89,
    compare_remove2 = 90,
    scout_list = 91,
    scout_attribute_previous = 92,
    shortlist_previous = 93,
    local_refresh = 94,
    shortlist_page_next = 95,
    shortlist_page_previous = 96,
    tactic_180 = 180,
    tactic_181 = 181,
    tactic_182 = 182,
    tactic_183 = 183,
    tactic_184 = 184,
    tactic_185 = 185,
    tactic_186 = 186,
    tactic_187 = 187,
    tactic_188 = 188,
    tactic_197 = 197,
    tactic_300 = 300,
    tactic_301 = 301,
    tactic_302 = 302,
    tactic_303 = 303,
    tactic_304 = 304,
    tactic_305 = 305,
    tactic_306 = 306,
    tactic_307 = 307,
    tactic_308 = 308,
    tactic_309 = 309,
    tactic_310 = 310,
    tactic_311 = 311,
    tactic_312 = 312,
    tactic_313 = 313,
    tactic_314 = 314,
    tactic_315 = 315,
    tactic_400 = 400,
    tactic_401 = 401,
    tactic_402 = 402,
    tactic_403 = 403,
    tactic_404 = 404,
    tactic_405 = 405,
    tactic_406 = 406,
    tactic_407 = 407,
    tactic_408 = 408,
    tactic_409 = 409,
    tactic_410 = 410,
    tactic_411 = 411,
    tactic_412 = 412,
    tactic_413 = 413,
    tactic_414 = 414,
    tactic_415 = 415,
    tactic_450 = 450,
    tactic_451 = 451,
    tactic_452 = 452,
    tactic_453 = 453,
    tactic_454 = 454,
    tactic_455 = 455,
    tactic_456 = 456,
    tactic_457 = 457,
    tactic_458 = 458,
    tactic_459 = 459,
    tactic_460 = 460,
    tactic_461 = 461,
    tactic_462 = 462,
    tactic_463 = 463,
    tactic_464 = 464,
    tactic_465 = 465,
    template_500 = 500,
    template_501 = 501,
    template_502 = 502,
    template_503 = 503,
    template_504 = 504,
    template_505 = 505,
    template_506 = 506,
    template_507 = 507,
    template_508 = 508,
    template_509 = 509,
    template_510 = 510,
    template_511 = 511,
    template_512 = 512,
    template_513 = 513,
    template_514 = 514,
    template_515 = 515,
    template_516 = 516,
    template_517 = 517,
    template_518 = 518,
    template_519 = 519,
    template_520 = 520,
    template_521 = 521,
    template_522 = 522,
    template_523 = 523,
    template_524 = 524,
    template_525 = 525,
    template_526 = 526,
    template_530 = 530,
    template_531 = 531,
    template_532 = 532,
    template_533 = 533,
    template_534 = 534,
    template_600 = 600,
    template_601 = 601,
    template_602 = 602,
    template_603 = 603,
    template_604 = 604,
    template_605 = 605,
    template_606 = 606,
    template_607 = 607,
    template_608 = 608,
    template_609 = 609,
    template_610 = 610,
    template_611 = 611,
    template_612 = 612,
    template_613 = 613,
    template_614 = 614,
    template_615 = 615,
    template_616 = 616,
    template_617 = 617,
    template_618 = 618,
    template_619 = 619,
    template_620 = 620,
    template_621 = 621,
    template_622 = 622,
    template_623 = 623,
    template_624 = 624,
    template_625 = 625,
    template_626 = 626,
    template_627 = 627,
    template_628 = 628,
    template_629 = 629,
    template_630 = 630,
    template_631 = 631,
    template_632 = 632,
    template_633 = 633,
    template_634 = 634,
    template_635 = 635,
    template_636 = 636,
    template_637 = 637,
    template_638 = 638,
    template_639 = 639,
    template_640 = 640,
    template_641 = 641,
    template_642 = 642,
    template_643 = 643,
    template_644 = 644,
    template_645 = 645,
    template_646 = 646,
    template_647 = 647,
    template_648 = 648,
    template_649 = 649,
    template_650 = 650,
    template_651 = 651,
    template_652 = 652,
    template_653 = 653,
    template_654 = 654,
    template_655 = 655,
    template_656 = 656,
    template_657 = 657,
    template_660 = 660,
    template_661 = 661,
    template_662 = 662,
    template_663 = 663,
    template_664 = 664,
    template_665 = 665,
    template_666 = 666,
    template_667 = 667,
    template_668 = 668,
    template_669 = 669,
    template_670 = 670,
    template_671 = 671,
    template_672 = 672,
    template_673 = 673,
    template_674 = 674,
    template_675 = 675,
    template_700 = 700,
    template_701 = 701,
    template_702 = 702,
    template_703 = 703,
    template_704 = 704,
    template_705 = 705,
    template_706 = 706,
    template_707 = 707,
    template_708 = 708,
    template_709 = 709,
    template_710 = 710,
    template_711 = 711,
    template_712 = 712,
    template_713 = 713,
    template_714 = 714,
    template_715 = 715,
    template_716 = 716,
    template_717 = 717,
    template_718 = 718,
    template_719 = 719,
    template_720 = 720,
    template_721 = 721,
    template_722 = 722,
    template_723 = 723,
    template_724 = 724,
    template_725 = 725,
    template_726 = 726,
    template_727 = 727,
    template_728 = 728,
    template_729 = 729,
    template_730 = 730,
    template_731 = 731,
    template_732 = 732,
    template_733 = 733,
    template_734 = 734,
    template_735 = 735,
    template_736 = 736,
    template_737 = 737,
    template_738 = 738,
    template_739 = 739,
    template_740 = 740,
    template_741 = 741,
    template_742 = 742,
    template_743 = 743,
    template_744 = 744,
    template_745 = 745,
    template_746 = 746,
    template_747 = 747,
    template_748 = 748,
    template_749 = 749,
    template_750 = 750,
    template_751 = 751,
    template_752 = 752,
    template_753 = 753,
    template_754 = 754,
    template_755 = 755,
    template_756 = 756,
    template_757 = 757,
    template_758 = 758,
    template_759 = 759,
    template_760 = 760,
    template_761 = 761,
    template_762 = 762,
    template_763 = 763,
    template_764 = 764,
    template_765 = 765,
    template_766 = 766,
    template_767 = 767,
    template_768 = 768,
    reputation_edit0 = 284,
    reputation_edit1 = 285,
    reputation_edit2 = 286,
    reputation_picker = 287,
    fatigue_edit = 288,
    height_edit = 289,
    club_profile0 = 290,
    club_profile1 = 291,
    club_profile2 = 292,
    club_profile3 = 293,
    club_profile4 = 294,
    club_profile5 = 295,
    club_profile6 = 296,
    template_783 = 783,
    template_784 = 784,
    template_785 = 785,
    template_786 = 786,
    template_787 = 787,
    template_788 = 788,
    template_789 = 789,
    template_790 = 790,
    template_791 = 791,
    template_792 = 792,
    template_793 = 793,
    template_794 = 794,
    template_795 = 795,
    template_796 = 796,
    template_797 = 797,
    template_798 = 798,
    position_picker = 269,
    position_edit0 = 270,
    position_edit1 = 271,
    position_edit2 = 272,
    position_edit3 = 273,
    position_edit4 = 274,
    position_edit5 = 275,
    position_edit6 = 276,
    position_edit7 = 277,
    position_edit8 = 278,
    position_edit9 = 279,
    position_edit10 = 280,
    position_edit11 = 281,
    position_edit12 = 282,
    position_edit13 = 283,
    template_769 = 769,
    template_770 = 770,
    template_771 = 771,
    template_772 = 772,
    template_773 = 773,
    template_774 = 774,
    template_775 = 775,
    template_776 = 776,
    template_777 = 777,
    template_778 = 778,
    template_779 = 779,
    template_780 = 780,
    template_781 = 781,
    template_782 = 782,
    attribute_picker = 198,
    edit_attribute0 = 200,
    edit_attribute1 = 201,
    edit_attribute2 = 202,
    edit_attribute3 = 203,
    edit_attribute4 = 204,
    edit_attribute5 = 205,
    edit_attribute6 = 206,
    edit_attribute7 = 207,
    edit_attribute8 = 208,
    edit_attribute9 = 209,
    edit_attribute10 = 210,
    edit_attribute11 = 211,
    edit_attribute12 = 212,
    edit_attribute13 = 213,
    edit_attribute14 = 214,
    edit_attribute15 = 215,
    edit_attribute16 = 216,
    edit_attribute17 = 217,
    edit_attribute18 = 218,
    edit_attribute19 = 219,
    edit_attribute20 = 220,
    edit_attribute21 = 221,
    edit_attribute22 = 222,
    edit_attribute23 = 223,
    edit_attribute24 = 224,
    edit_attribute25 = 225,
    edit_attribute26 = 226,
    edit_attribute27 = 227,
    edit_attribute28 = 228,
    edit_attribute29 = 229,
    edit_attribute30 = 230,
    edit_attribute31 = 231,
    edit_attribute32 = 232,
    edit_attribute33 = 233,
    edit_attribute34 = 234,
    edit_attribute35 = 235,
    edit_attribute36 = 236,
    edit_attribute37 = 237,
    edit_attribute38 = 238,
    edit_attribute39 = 239,
    edit_attribute40 = 240,
    edit_attribute41 = 241,
    edit_attribute42 = 242,
    edit_attribute43 = 243,
    edit_attribute44 = 244,
    edit_attribute45 = 245,
    edit_attribute46 = 246,
    edit_attribute47 = 247,
    edit_attribute48 = 248,
    edit_attribute49 = 249,
    edit_attribute50 = 250,
    edit_attribute51 = 251,
    edit_attribute52 = 252,
    edit_attribute53 = 253,
    edit_attribute54 = 254,
    edit_attribute55 = 255,
    edit_attribute56 = 256,
    edit_attribute57 = 257,
    edit_attribute58 = 258,
    edit_attribute59 = 259,
    edit_attribute60 = 260,
    edit_attribute61 = 261,
    player0 = 100,
    player1 = 101,
    player2 = 102,
    player3 = 103,
    player4 = 104,
    player5 = 105,
    player6 = 106,
    player7 = 107,
    player8 = 108,
    player9 = 109,
    player10 = 110,
    player11 = 111,
    player12 = 112,
    player13 = 113,
    player14 = 114,
    player15 = 115,
    player16 = 116,
    player17 = 117,
    player18 = 118,
    player19 = 119,
    player20 = 120,
    player21 = 121,
    player22 = 122,
    player23 = 123,
    player24 = 124
);
static STATUS: Mutex<Option<Value>> = Mutex::new(None);
thread_local! { static STATE: RefCell<Option<State>> = const { RefCell::new(None) }; }

unsafe extern "C" {
    static _dispatch_main_q: u8;
    fn dispatch_async_f(queue: P, context: P, function: extern "C" fn(P));
    fn dispatch_after_f(when: u64, queue: P, context: P, function: extern "C" fn(P));
    fn dispatch_time(when: u64, delta: i64) -> u64;
}

pub(crate) fn enabled() -> bool {
    // Production always uses the game's real content page. A missing launch
    // variable must never silently open the historical floating panel.
    !cfg!(feature = "legacy-overlay")
        || std::env::var_os("FM27_NATIVE_PAGE").is_some_and(|value| value == "1")
}
pub(crate) fn status() -> Value {
    STATUS
        .lock()
        .ok()
        .and_then(|v| v.clone())
        .unwrap_or_else(|| json!({"stage":"notStarted"}))
}
pub(crate) fn open_from_navigation() {
    OPEN.store(true, Ordering::Release);
}
extern "C" fn close_clicked() {
    CLOSE.store(true, Ordering::Release);
}
extern "C" fn load_clicked() {
    LOAD.store(true, Ordering::Release);
}
struct Config {
    assembly: PathBuf,
    bridge: PathBuf,
}
pub(crate) fn start(assembly: &Path, bridge: &Path) {
    if STARTED.swap(true, Ordering::AcqRel) {
        return;
    }
    let config = Box::new(Config {
        assembly: assembly.into(),
        bridge: bridge.into(),
    });
    unsafe {
        dispatch_async_f(
            ptr::addr_of!(_dispatch_main_q).cast_mut().cast(),
            Box::into_raw(config).cast(),
            tick,
        );
    }
}

#[derive(Clone)]
struct Roster {
    summary: Value,
    players: Vec<Value>,
}
struct Loaded {
    roster: Roster,
    policy: Value,
    dashboard: Value,
    observed: Instant,
    detail: Value,
    conversation: Value,
    inspection: Value,
    journal: Value,
    view_error: Option<String>,
    ratings_revision: u64,
}
#[derive(Clone, Default)]
struct WorkspaceSelection {
    player: Option<u64>,
    field: Option<String>,
}
#[derive(Clone)]
enum WorkspacePurpose {
    Load,
    Projection,
    Publication {
        policy: Value,
        captured_at: String,
        revision: String,
    },
    Retry {
        policy: Value,
    },
    Committed {
        policy: Value,
        revision: String,
    },
}
impl WorkspacePurpose {
    fn captures(&self) -> bool {
        matches!(self, Self::Load | Self::Retry { .. })
    }
    fn preserves(&self, incoming: &Value) -> bool {
        match self {
            Self::Load => false,
            Self::Projection => true,
            Self::Publication { policy, .. }
            | Self::Retry { policy }
            | Self::Committed { policy, .. } => same_workspace(policy, incoming),
        }
    }
}
struct ConfirmedCapture {
    summary: Value,
    host: String,
}
struct WorkspaceReply {
    purpose: WorkspacePurpose,
    capture: Option<ConfirmedCapture>,
    projection: Result<Loaded>,
}
struct Guarded {
    value: Value,
    policy: Value,
    observed: Instant,
    ratings_revision: Option<u64>,
}
#[derive(Clone)]
struct CartDraft {
    name: String,
    request: Value,
}
#[derive(Clone, Copy)]
enum CopyPlayerValue {
    Name,
    Id,
}
fn private_edit(field: &str) -> bool {
    preferred_move_ui(field).is_some_and(|entry| entry.hidden)
        || matches!(
            field,
            "currentAbility"
                | "potentialAbility"
                | "consistency"
                | "dirtiness"
                | "importantMatches"
                | "injuryProneness"
                | "versatility"
                | "adaptability"
                | "ambition"
                | "loyalty"
                | "pressure"
                | "professionalism"
                | "sportsmanship"
                | "temperament"
                | "controversy"
                | "currentReputation"
                | "homeReputation"
                | "worldReputation"
                | "fatigue"
                | "clubTrainingFacilities"
                | "clubYouthFacilities"
                | "clubYouthCoaching"
                | "clubYouthRecruitment"
                | "clubYouthImportance"
                | "clubCorporateFacilities"
                | "clubReputation"
                | "playerWeeklyWage"
                | "contractEndDate"
                | "morale"
        )
}
fn valid_batch_id(id: &str) -> bool {
    id.len() == 32
        && id
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}
fn batch_is_active(value: &Value) -> bool {
    matches!(value["state"].as_str(), Some("queued" | "running"))
}
#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum PendingKind {
    #[default]
    Read,
    Capture,
    Mutation,
    LocalWrite,
}
#[derive(Clone)]
struct UndoToken {
    operation: String,
    uid: u64,
    revision: String,
}
fn receipt_uid(value: &Value) -> Option<u64> {
    value["request"]["context"]["playerUid"]
        .as_u64()
        .or_else(|| value["playerId"].as_u64())
}
fn receipt_revision(value: &Value) -> Option<&str> {
    value["request"]["context"]["captureRevision"]
        .as_str()
        .or_else(|| value["captureRevision"].as_str())
}
fn receipt_projection_revision(value: &Value) -> Option<&str> {
    value["refresh"]["rosterRevision"]
        .as_str()
        .filter(|_| value["refresh"]["state"] == "refreshed")
        .or_else(|| value["undo"]["captureRevision"].as_str())
        .or_else(|| receipt_revision(value))
}
fn receipt_field(value: &Value) -> Option<&str> {
    value["request"]["field"]
        .as_str()
        .or_else(|| value["field"].as_str())
}
fn take_result<T>(receiver: &mut Option<Receiver<Result<T>>>) -> Option<Result<T>> {
    let result = match receiver.as_ref()?.try_recv() {
        Ok(result) => Some(result),
        Err(mpsc::TryRecvError::Disconnected) => Some(Err("Asistan bağlantısı kapandı.".into())),
        Err(mpsc::TryRecvError::Empty) => None,
    };
    if result.is_some() {
        *receiver = None;
    }
    result
}
impl UndoToken {
    fn from_receipt(value: &Value) -> Option<Self> {
        if value["direction"] != "apply" || value["state"] != "confirmed" {
            return None;
        }
        let undo = &value["undo"];
        let operation = undo["operationId"].as_str()?;
        let revision = undo["captureRevision"].as_str()?;
        let uid = undo["playerId"].as_u64()?;
        if value["operationId"] != operation
            || receipt_uid(value) != Some(uid)
            || operation.len() != 32
            || !operation
                .bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
            || !(1..=i32::MAX as u64).contains(&uid)
            || !valid_revision(revision)
        {
            return None;
        }
        Some(Self {
            operation: operation.into(),
            uid,
            revision: revision.into(),
        })
    }
    fn matches(&self, uid: Option<u64>, revision: Option<&str>) -> bool {
        uid == Some(self.uid) && revision == Some(self.revision.as_str())
    }
}
#[derive(Clone, Copy)]
enum LocalView {
    Finance {
        kind: FinanceKind,
        offset: usize,
        sequence: u64,
    },
    Staff,
    ListFiles,
    ListFilePreview,
    ListChange,
    ListImportPreview,
    ExportOptions,
    QuickTools,
    Favourites,
    Filters,
    Search,
    Lists,
    Comparison,
    Development,
}
#[derive(Default)]
struct LocalWorkspace {
    staff: Value,
    staff_offset: usize,
    fields: HashMap<String, String>,
    inputs: HashMap<String, usize>,
    query: Value,
    search: Value,
    lists: Value,
    favourites: Value,
    favourite_offset: usize,
    filters: Value,
    filter_offset: usize,
    filter_selected: Option<String>,
    saved_running: Option<String>,
    list: Option<i64>,
    list_offset: usize,
    compare_ids: Vec<u64>,
    comparison: Value,
    development: Value,
    development_player: Option<u64>,
    attribute: usize,
    history_attribute: usize,
    hidden_attribute: bool,
    trait_filter_open: bool,
    trait_filter_page: usize,
    offset: usize,
    reload: bool,
    export_notice: Option<String>,
    quick_mode: bool,
    quick_running: Option<String>,
    quick_history: Value,
    quick_help: Value,
    quick_history_offset: usize,
    quick_tools_reload: bool,
    export_open: bool,
    export_options: Value,
    export_columns: Vec<String>,
    export_initialized: bool,
    export_column_offset: usize,
    export_target: usize,
    export_options_reload: bool,
    list_tab: usize,
    list_preview: Value,
    list_preview_input: String,
    list_matched_confirm: bool,
    list_import_offset: usize,
    preferred_list: Option<i64>,
    list_page: Value,
    list_membership: Value,
    list_files: Value,
    list_file_selected: Option<String>,
    list_file_offset: usize,
    list_preview_is_file: bool,
}
const ATTRIBUTES: &[&str] = &[
    "acceleration",
    "pace",
    "stamina",
    "strength",
    "agility",
    "balance",
    "jumpingReach",
    "naturalFitness",
    "leftFoot",
    "rightFoot",
    "passing",
    "firstTouch",
    "technique",
    "dribbling",
    "finishing",
    "crossing",
    "tackling",
    "marking",
    "heading",
    "corners",
    "freeKickTaking",
    "longShots",
    "longThrows",
    "penaltyTaking",
    "positioning",
    "anticipation",
    "decisions",
    "vision",
    "offTheBall",
    "teamwork",
    "workRate",
    "composure",
    "concentration",
    "aggression",
    "bravery",
    "determination",
    "flair",
    "leadership",
    "reflexes",
    "handling",
    "aerialReach",
    "oneOnOnes",
    "kicking",
    "commandOfArea",
    "communication",
    "eccentricity",
    "rushingOut",
    "tendencyToPunch",
    "throwing",
];
const EDIT_ATTRIBUTES: &[&str] = &[
    "acceleration",
    "pace",
    "stamina",
    "strength",
    "agility",
    "balance",
    "jumpingReach",
    "naturalFitness",
    "leftFoot",
    "rightFoot",
    "passing",
    "firstTouch",
    "technique",
    "dribbling",
    "finishing",
    "crossing",
    "tackling",
    "marking",
    "heading",
    "corners",
    "freeKickTaking",
    "longShots",
    "longThrows",
    "penaltyTaking",
    "positioning",
    "anticipation",
    "decisions",
    "vision",
    "offTheBall",
    "teamwork",
    "workRate",
    "composure",
    "concentration",
    "aggression",
    "bravery",
    "determination",
    "flair",
    "leadership",
    "reflexes",
    "handling",
    "aerialReach",
    "oneOnOnes",
    "kicking",
    "commandOfArea",
    "communication",
    "eccentricity",
    "rushingOut",
    "tendencyToPunch",
    "throwing",
    "consistency",
    "dirtiness",
    "importantMatches",
    "injuryProneness",
    "versatility",
    "adaptability",
    "ambition",
    "loyalty",
    "pressure",
    "professionalism",
    "sportsmanship",
    "temperament",
    "controversy",
];
#[derive(Clone, Copy)]
struct PreferredMoveUi {
    key: &'static str,
    label: &'static str,
    hidden: bool,
}
const PREFERRED_MOVES_UI: &[PreferredMoveUi] = &[
    PreferredMoveUi {
        key: "traitRunsWithBallDownLeft",
        label: "Runs With Ball Down Left",
        hidden: false,
    },
    PreferredMoveUi {
        key: "traitRunsWithBallDownRight",
        label: "Runs With Ball Down Right",
        hidden: false,
    },
    PreferredMoveUi {
        key: "traitRunsWithBallThroughTheCentre",
        label: "Runs With Ball Through The Centre",
        hidden: false,
    },
    PreferredMoveUi {
        key: "traitGetsIntoOppositionArea",
        label: "Gets Into Opposition Area",
        hidden: false,
    },
    PreferredMoveUi {
        key: "traitMovesIntoChannels",
        label: "Moves Into Channels",
        hidden: false,
    },
    PreferredMoveUi {
        key: "traitGetsForwardWheneverPossible",
        label: "Gets Forward Whenever Possible",
        hidden: false,
    },
    PreferredMoveUi {
        key: "traitPlaysShortSimplePasses",
        label: "Plays Short Simple Passes",
        hidden: false,
    },
    PreferredMoveUi {
        key: "traitTriesKillerBallsOften",
        label: "Tries Killer Balls Often",
        hidden: false,
    },
    PreferredMoveUi {
        key: "traitShootsFromDistance",
        label: "Shoots From Distance",
        hidden: false,
    },
    PreferredMoveUi {
        key: "traitShootsWithPower",
        label: "Shoots With Power",
        hidden: false,
    },
    PreferredMoveUi {
        key: "traitPlacesShots",
        label: "Places Shots",
        hidden: false,
    },
    PreferredMoveUi {
        key: "traitCurlsBall",
        label: "Curls Ball",
        hidden: false,
    },
    PreferredMoveUi {
        key: "traitLikesToRoundKeeper",
        label: "Likes To Round Keeper",
        hidden: false,
    },
    PreferredMoveUi {
        key: "traitLikesToTryToBreakOffsideTrap",
        label: "Likes To Try To Break Offside Trap",
        hidden: false,
    },
    PreferredMoveUi {
        key: "traitArguesWithOfficials",
        label: "Argues With Officials",
        hidden: false,
    },
    PreferredMoveUi {
        key: "traitLikesToLobKeeper",
        label: "Likes To Lob Keeper",
        hidden: false,
    },
    PreferredMoveUi {
        key: "traitPlaysNoThroughBalls",
        label: "Plays No Through Balls",
        hidden: false,
    },
    PreferredMoveUi {
        key: "traitDwellsOnBall",
        label: "Dwells On Ball",
        hidden: false,
    },
    PreferredMoveUi {
        key: "traitArrivesLateInOppositionArea",
        label: "Arrives Late In Opposition Area",
        hidden: false,
    },
    PreferredMoveUi {
        key: "traitTriesToPlayWayOutOfTrouble",
        label: "Tries To Play Way Out Of Trouble",
        hidden: false,
    },
    PreferredMoveUi {
        key: "traitStaysBackAtAllTimes",
        label: "Stays Back At All Times",
        hidden: false,
    },
    PreferredMoveUi {
        key: "traitDivesIntoTackles",
        label: "Dives Into Tackles",
        hidden: false,
    },
    PreferredMoveUi {
        key: "traitDoesNotDiveIntoTackles",
        label: "Does Not Dive Into Tackles",
        hidden: false,
    },
    PreferredMoveUi {
        key: "traitHitsFreeKicksWithPower",
        label: "Hits Free Kicks With Power",
        hidden: false,
    },
    PreferredMoveUi {
        key: "traitRunsWithBallOften",
        label: "Runs With Ball Often",
        hidden: false,
    },
    PreferredMoveUi {
        key: "traitRunsWithBallRarely",
        label: "Runs With Ball Rarely",
        hidden: false,
    },
    PreferredMoveUi {
        key: "traitAvoidsUsingWeakerFoot",
        label: "Avoids Using Weaker Foot",
        hidden: false,
    },
    PreferredMoveUi {
        key: "traitTriesLongRangeFreeKicks",
        label: "Tries Long Range Free Kicks",
        hidden: false,
    },
    PreferredMoveUi {
        key: "traitCutsInsideFromBothWings",
        label: "Cuts Inside From Both Wings",
        hidden: false,
    },
    PreferredMoveUi {
        key: "traitPlaysOneTwos",
        label: "Plays One-Twos",
        hidden: false,
    },
    PreferredMoveUi {
        key: "traitDictatesTempo",
        label: "Dictates Tempo",
        hidden: false,
    },
    PreferredMoveUi {
        key: "traitAttemptsOverheadKicks",
        label: "Attempts Overhead Kicks",
        hidden: false,
    },
    PreferredMoveUi {
        key: "traitKnocksBallPastOpponent",
        label: "Knocks Ball Past Opponent",
        hidden: false,
    },
    PreferredMoveUi {
        key: "traitTriesLongRangePasses",
        label: "Tries Long Range Passes",
        hidden: false,
    },
    PreferredMoveUi {
        key: "traitLikesToSwitchBallToWideAreas",
        label: "Likes To Switch Ball To Wide Areas",
        hidden: false,
    },
    PreferredMoveUi {
        key: "traitComesDeepToGetBall",
        label: "Comes Deep To Get Ball",
        hidden: false,
    },
    PreferredMoveUi {
        key: "traitHugsLine",
        label: "Hugs Line",
        hidden: false,
    },
    PreferredMoveUi {
        key: "traitLooksForPassRatherThanAttemptingToScore",
        label: "Looks For Pass Rather Than Attempting To Score",
        hidden: false,
    },
    PreferredMoveUi {
        key: "traitMarksOpponentTightly",
        label: "Marks Opponent Tightly",
        hidden: false,
    },
    PreferredMoveUi {
        key: "traitPlaysWithBackToGoal",
        label: "Plays With Back To Goal",
        hidden: false,
    },
    PreferredMoveUi {
        key: "traitPossessesLongFlatThrow",
        label: "Possesses Long Flat Throw",
        hidden: false,
    },
    PreferredMoveUi {
        key: "traitStopsPlay",
        label: "Stops Play",
        hidden: false,
    },
    PreferredMoveUi {
        key: "traitTriesFirstTimeShots",
        label: "Tries First Time Shots",
        hidden: false,
    },
    PreferredMoveUi {
        key: "traitUsesLongThrowToStartCounterAttacks",
        label: "Uses Long Throw To Start Counter Attacks",
        hidden: false,
    },
    PreferredMoveUi {
        key: "traitRefrainsFromTakingLongShots",
        label: "Refrains From Taking Long Shots",
        hidden: false,
    },
    PreferredMoveUi {
        key: "traitPenaltyBoxPlayer",
        label: "Penalty Box Player",
        hidden: false,
    },
    PreferredMoveUi {
        key: "traitCutsInsideFromLeftWing",
        label: "Cuts Inside From Left Wing",
        hidden: false,
    },
    PreferredMoveUi {
        key: "traitCutsInsideFromRightWing",
        label: "Cuts Inside From Right Wing",
        hidden: false,
    },
    PreferredMoveUi {
        key: "traitCrossesEarly",
        label: "Crosses Early",
        hidden: false,
    },
    PreferredMoveUi {
        key: "traitBringBallOutOfDefence",
        label: "Bring Ball Out of Defence",
        hidden: false,
    },
    PreferredMoveUi {
        key: "traitLikesBallPlayedIntoFeet",
        label: "Likes Ball Played Into Feet",
        hidden: false,
    },
    PreferredMoveUi {
        key: "traitUsesOutsideOfFoot",
        label: "Uses Outside Of Foot",
        hidden: false,
    },
    PreferredMoveUi {
        key: "traitWindsUpOpponents",
        label: "Winds Up Opponents",
        hidden: false,
    },
    PreferredMoveUi {
        key: "traitMovesBallToRightFootBeforeDribbleAttempt",
        label: "Moves Ball To Right Foot Before Dribble Attempt",
        hidden: false,
    },
    PreferredMoveUi {
        key: "traitMovesBallToLeftFootBeforeDribbleAttempt",
        label: "Moves Ball To Left Foot Before Dribble Attempt",
        hidden: false,
    },
    PreferredMoveUi {
        key: "traitTriesTricks",
        label: "Tries Tricks",
        hidden: false,
    },
    PreferredMoveUi {
        key: "traitGetsCrowdGoing",
        label: "Gets Crowd Going",
        hidden: false,
    },
    PreferredMoveUi {
        key: "traitLikesToBeatOpponentRepeatedly",
        label: "Likes To Beat Opponent Repeatedly",
        hidden: false,
    },
    PreferredMoveUi {
        key: "traitPlaysBallWithFeet",
        label: "Plays Ball With Feet",
        hidden: false,
    },
    PreferredMoveUi {
        key: "traitDemandsToTakeFreeKicks",
        label: "Demands to Take Free Kicks",
        hidden: true,
    },
    PreferredMoveUi {
        key: "traitDemandsToTakePenalties",
        label: "Demands to Take Penalties",
        hidden: true,
    },
];
fn preferred_move_ui(key: &str) -> Option<&'static PreferredMoveUi> {
    PREFERRED_MOVES_UI.iter().find(|entry| entry.key == key)
}
fn ui_field_label(key: &str) -> &str {
    preferred_move_ui(key).map_or_else(|| crate::workspace::field_label(key), |entry| entry.label)
}
fn preferred_move_observed(value: &Value, key: &str) -> Option<bool> {
    preferred_move_ui(key)?;
    value.get(key)?.as_bool()
}
/// Pure query intent only: no memory inspection, editor context or write.
fn set_trait_filter(
    query: &mut Value,
    index: usize,
    expected: Option<bool>,
    hidden: bool,
) -> Result<()> {
    let entry = PREFERRED_MOVES_UI
        .get(index)
        .ok_or("Hareket koşulu tanımlı listede yok.")?;
    if entry.hidden && !hidden {
        return Err("Bu hareket koşulu için Gizli bilgiler açık olmalı.".into());
    }
    if !query.is_null() && !query.is_object() {
        return Err("Oyuncu filtreleri doğrulanamadı.".into());
    }
    let mut object = query.as_object().cloned().unwrap_or_default();
    let mut rules = match object.get("preferredMoves") {
        None => serde_json::Map::new(),
        Some(value) => value
            .as_object()
            .cloned()
            .ok_or("Hareket koşulları nesne olmalı.")?,
    };
    if rules.len() > 16
        || rules.iter().any(|(key, value)| {
            preferred_move_ui(key).is_none_or(|entry| entry.hidden && !hidden)
                || !value.is_boolean()
        })
    {
        return Err("Hareket koşulları en fazla16 tanımlı açık / kapalı değer içermeli.".into());
    }
    if let Some(value) = expected {
        if !rules.contains_key(entry.key) && rules.len() >= 16 {
            return Err("En fazla16 hareket koşulu seçebilirsin; önce bir koşulu kaldır.".into());
        }
        rules.insert(entry.key.into(), json!(value));
    } else {
        rules.remove(entry.key);
    }
    if rules.is_empty() {
        object.remove("preferredMoves");
    } else {
        object.insert("preferredMoves".into(), Value::Object(rules));
    }
    *query = Value::Object(object);
    Ok(())
}
fn preferred_move_state(value: Option<bool>) -> &'static str {
    match value {
        Some(true) => "Açık",
        Some(false) => "Kapalı",
        None => "Bilinmiyor",
    }
}
const REPUTATION_EDIT_FIELDS: &[&str] = &["currentReputation", "homeReputation", "worldReputation"];
const HEALTH_PERSONAL_EDIT_FIELDS: &[&str] = &["fatigue", "heightCm"];
const SHARPNESS_EDIT_FIELD: &str = "matchSharpnessPercent";
const MORALE_EDIT_FIELD: &str = "morale";
const CONTRACT_EDIT_FIELDS: &[&str] = &["playerWeeklyWage", "contractEndDate"];
const CLUB_PROFILE_EDIT_FIELDS: &[&str] = &[
    "clubTrainingFacilities",
    "clubYouthFacilities",
    "clubYouthCoaching",
    "clubYouthRecruitment",
    "clubYouthImportance",
    "clubCorporateFacilities",
    "clubReputation",
];
fn club_edit(field: &str) -> bool {
    CLUB_PROFILE_EDIT_FIELDS.contains(&field)
        || matches!(
            field,
            "clubBalance" | "clubTransferBudget" | "clubWeeklyWageBudget"
        )
}
const POSITION_EDIT_FIELDS: &[&str] = &[
    "positionGoalkeeper",
    "positionDefenderLeft",
    "positionDefenderCentre",
    "positionDefenderRight",
    "positionDefensiveMidfielder",
    "positionWingBackLeft",
    "positionWingBackRight",
    "positionMidfielderLeft",
    "positionMidfielderCentre",
    "positionMidfielderRight",
    "positionAttackingMidfielderLeft",
    "positionAttackingMidfielderCentre",
    "positionAttackingMidfielderRight",
    "positionStriker",
];
const HIDDEN_ATTRIBUTES: &[&str] = &[
    "consistency",
    "importantMatches",
    "injuryProneness",
    "versatility",
    "professionalism",
    "ambition",
    "pressure",
    "temperament",
    "loyalty",
    "adaptability",
    "sportsmanship",
    "controversy",
    "dirtiness",
];
impl LocalWorkspace {
    fn clear_projection(&mut self) {
        self.staff = Value::Null;
        self.staff_offset = 0;
        self.list_page = Value::Null;
        self.list_membership = Value::Null;
        self.list_files = Value::Null;
        self.search = Value::Null;
        self.lists = Value::Null;
        self.favourites = Value::Null;
        self.filters = Value::Null;
        self.comparison = Value::Null;
        self.development = Value::Null;
        self.development_player = None;
        self.quick_history = Value::Null;
        self.quick_help = Value::Null;
        self.quick_tools_reload = true;
        self.export_options = Value::Null;
        self.export_options_reload = true;
        self.list_preview = Value::Null;
        self.list_preview_input.clear();
        self.list_matched_confirm = false;
        self.inputs.clear();
        self.reload = true;
    }
    fn revoke_saved_filter_projection(&mut self) {
        self.trait_filter_page = 0;
        self.fields.remove("filterName");
        self.filter_selected = None;
        self.saved_running = None;
        self.fields.remove("quickQuery");
        self.quick_running = None;
        self.quick_history = Value::Null;
        self.quick_history_offset = 0;
        self.search = Value::Null;
        self.quick_tools_reload = true;
        self.export_columns.clear();
        self.export_initialized = false;
        self.export_column_offset = 0;
    }
    fn revoke_private(&mut self) {
        self.fields.remove("minCa");
        self.fields.remove("minPa");
        self.hidden_attribute = false;
        if let Some(query) = self.query.as_object_mut() {
            query.remove("minCa");
            query.remove("minPa");
            if let Some(moves) = query
                .get_mut("preferredMoves")
                .and_then(Value::as_object_mut)
            {
                moves.retain(|key, _| preferred_move_ui(key).is_none_or(|entry| !entry.hidden));
            }
            if matches!(
                query.get("sort").and_then(Value::as_str),
                Some("ability" | "potential")
            ) {
                query.insert("sort".into(), json!("name"));
            }
            if let Some(rules) = query.get_mut("attributes").and_then(Value::as_array_mut) {
                rules.retain(|rule| rule["hidden"] != true);
            }
        }
    }
    fn attribute_key(&self) -> &'static str {
        let keys = if self.hidden_attribute {
            HIDDEN_ATTRIBUTES
        } else {
            ATTRIBUTES
        };
        keys[self.attribute % keys.len()]
    }
}
enum Response {
    StaffRead {
        data: Guarded,
        kind: StaffReadKind,
        revision: String,
        person_uid: u64,
    },
    StaffOutcome {
        id: String,
        result: Result<(Value, String)>,
    },
    NormalTacticPreview {
        data: Guarded,
        revision: String,
    },
    NormalTacticJournal {
        data: Guarded,
        revision: String,
    },
    NormalTacticOutcome {
        id: String,
        result: Result<(Value, String)>,
    },
    Reports {
        result: Result<Guarded>,
        revision: String,
        call: ReportCall,
        selection: Option<String>,
    },
    Ratings {
        data: Guarded,
        action: RatingAction,
    },
    AiEditReview {
        data: Guarded,
        revision: String,
        turn: i64,
        scope: String,
        host: String,
    },
    TacticFileSaved {
        data: Guarded,
        revision: String,
    },
    AiTacticReview {
        data: Guarded,
        revision: String,
        turn: i64,
        scope: String,
        host: String,
    },
    Template {
        data: Guarded,
        revision: String,
        kind: TemplateReply,
    },
    TemplateStage {
        data: Guarded,
        revision: String,
        index: usize,
    },
    Tactics {
        data: Guarded,
        revision: String,
    },
    TacticReview {
        data: Guarded,
        revision: String,
    },
    Workspace(Box<WorkspaceReply>),
    Detail(Guarded),
    Inspection(Guarded),
    Edit {
        value: Value,
        host: String,
    },
    Batch {
        value: Value,
        host: String,
    },
    Journal(Guarded),
    Local {
        view: LocalView,
        data: Guarded,
        revision: String,
        player: Option<u64>,
    },
    Export {
        value: Value,
        host: String,
    },
    ConversationExport {
        value: Value,
        host: String,
    },
    ListExport {
        value: Value,
        host: String,
    },
}
fn workspace_policy(path: &Path) -> Result<Value> {
    let (mut value, instance) = crate::overlay::bridge_bound(path, "workspacePolicy", Value::Null)?;
    value
        .as_object_mut()
        .ok_or("Bilgi tercihleri doğrulanamadı.")?
        .insert("hostInstance".into(), json!(instance));
    Ok(value)
}
fn host_changed(authority: &Value, incoming: &Value) -> bool {
    authority["hostInstance"].as_str().is_some()
        && incoming["hostInstance"].as_str().is_some()
        && authority["hostInstance"] != incoming["hostInstance"]
}
fn same_workspace(previous: &Value, incoming: &Value) -> bool {
    previous["scope"].as_str().is_some()
        && previous["hostInstance"].as_str().is_some()
        && previous["scope"] == incoming["scope"]
        && previous["hostInstance"] == incoming["hostInstance"]
}
fn valid_revision(revision: &str) -> bool {
    !revision.is_empty() && revision.len() <= 128 && !revision.chars().any(char::is_control)
}
fn observation_ready(value: &Value, revision: &Value) -> bool {
    value["state"] == "ready"
        && value["captureRevision"].as_str().is_some()
        && value["captureRevision"] == *revision
}
fn visibility_can_publish(started: Instant, barrier: Option<Instant>) -> bool {
    barrier.is_none_or(|barrier| started >= barrier)
}
#[derive(Debug, PartialEq, Eq)]
enum PolicyObservation {
    Stale,
    NewHost,
    Accept,
}
fn policy_observation(
    authority: &Value,
    accepted_at: Instant,
    incoming: &Value,
    started_at: Instant,
) -> PolicyObservation {
    if host_changed(authority, incoming) {
        return if started_at < accepted_at {
            PolicyObservation::Stale
        } else {
            PolicyObservation::NewHost
        };
    }
    if policy_can_advance(authority, incoming) {
        PolicyObservation::Accept
    } else {
        PolicyObservation::Stale
    }
}
fn guarded_read(path: &Path, method: &'static str, params: Value) -> Result<Guarded> {
    let observed = Instant::now();
    let policy = workspace_policy(path)?;
    let ratings_revision = if matches!(
        method,
        "rosterPage"
            | "rosterPlayer"
            | "scoutPlayers"
            | "runSavedPlayerFilter"
            | "comparePlayers"
            | "dashboard"
            | "quickSearchPlayers"
    ) {
        Some(rating_revision(path)?)
    } else {
        None
    };
    let value = crate::overlay::bridge(path, method, params)?;
    let after = workspace_policy(path)?;
    if after != policy
        || ratings_revision.is_some_and(|revision| rating_revision(path).ok() != Some(revision))
    {
        return Err("Bilgi tercihleri veya kariyer değişti. İsteği yeniden hazırla.".into());
    }
    Ok(Guarded {
        value,
        policy,
        observed,
        ratings_revision,
    })
}
fn rating_revision(path: &Path) -> Result<u64> {
    crate::overlay::bridge(path, "ratingRevision", json!({}))?["revision"]
        .as_u64()
        .ok_or_else(|| "Analiz ayarlarının sürümü doğrulanamadı.".into())
}
fn response_allowed(response: &Value, current: &Value) -> bool {
    !response.is_null() && response == current
}
// Revisions are monotonic for the lifetime of a host, including across
// career/capture scopes. Receipt scheduling cannot grant an older capability.
fn policy_can_advance(authority: &Value, incoming: &Value) -> bool {
    let Some(revision) = incoming["revision"].as_u64() else {
        return false;
    };
    if incoming["scope"].as_str().is_none()
        || incoming["editorEnabled"].as_bool().is_none()
        || incoming["hiddenInformation"].as_bool().is_none()
    {
        return false;
    }
    if authority.is_null() {
        return true;
    }
    match authority["revision"].as_u64() {
        Some(current) if revision > current => true,
        Some(current) if revision == current => incoming == authority,
        _ => false,
    }
}
#[derive(Debug, PartialEq, Eq)]
enum ResumeDecision {
    Restore,
    Reproject,
    Changed,
    Disconnected,
    RefreshRequired,
}
fn resume_decision(
    value: &Value,
    summary: Option<&Value>,
    policy: &Value,
) -> Result<ResumeDecision> {
    if value["connectionReady"].as_bool() != Some(true) {
        return Ok(ResumeDecision::Disconnected);
    }
    if value["observationStatus"]["state"] != "ready" {
        return Ok(ResumeDecision::RefreshRequired);
    }
    if value["unchanged"].as_bool() != Some(true) {
        return Ok(ResumeDecision::Changed);
    }
    if value["capturedAt"].as_str().is_none()
        || value["rosterRevision"].as_str().is_none()
        || value["workspacePolicy"].is_null()
    {
        return Err("Asistan oturumu doğrulanamadı. Load Game ile yeniden oku.".into());
    }
    if !observation_ready(&value["observationStatus"], &value["rosterRevision"]) {
        return Err("Asistan veri onayı ile kadro sürümü eşleşmiyor. Görünümü yeniden oku.".into());
    }
    if let Some(summary) = summary {
        if summary["source"] != "live"
            || summary["capturedAt"] != value["capturedAt"]
            || summary["rosterRevision"] != value["rosterRevision"]
        {
            return Ok(ResumeDecision::Changed);
        }
        if response_allowed(&value["workspacePolicy"], policy) {
            return Ok(ResumeDecision::Restore);
        }
    }
    Ok(ResumeDecision::Reproject)
}
fn text_chunks(text: &str) -> Vec<&str> {
    let mut rest = text;
    let mut chunks = Vec::new();
    while rest.len() > 3800 {
        let mut end = 3800;
        while !rest.is_char_boundary(end) {
            end -= 1;
        }
        chunks.push(&rest[..end]);
        rest = &rest[end..];
    }
    chunks.push(rest);
    chunks
}
fn read_workspace(
    path: &Path,
    purpose: &WorkspacePurpose,
    selection: &WorkspaceSelection,
    acknowledgement: &mut Option<ConfirmedCapture>,
) -> Result<Loaded> {
    let capture = purpose.captures();
    let observed = Instant::now();
    let ratings_revision = rating_revision(path)?;
    let mut policy = Value::Null;
    let roster = load_roster(|method, params| {
        if method == "captureRoster" {
            let (summary, host) = crate::overlay::bridge_bound(
                path,
                if capture { "captureRoster" } else { "summary" },
                params,
            )?;
            if capture {
                let public = crate::overlay::public_summary(&summary)
                    .ok_or("Canlı okuma onayı geçersiz.")?;
                if public["source"] != "live" {
                    return Err("Load Game gerçek bir canlı okuma döndürmedi.".into());
                }
                // This acknowledgement is independent of later visibility,
                // paging, policy or dashboard projection failures.
                *acknowledgement = Some(ConfirmedCapture {
                    summary: public,
                    host,
                });
            }
            policy = workspace_policy(path)?;
            Ok(summary)
        } else {
            crate::overlay::bridge(path, method, params)
        }
    })?;
    let dashboard = crate::overlay::bridge(path, "dashboard", Value::Null)?;
    if let WorkspacePurpose::Publication {
        captured_at,
        revision,
        ..
    } = purpose
    {
        if roster.summary["capturedAt"].as_str() != Some(captured_at)
            || roster.summary["rosterRevision"].as_str() != Some(revision)
        {
            return Err("Düzenleme sonrası kayıt değişti. Güncel görünümü yeniden oku.".into());
        }
    }
    if let WorkspacePurpose::Committed { revision, .. } = purpose {
        if roster.summary["rosterRevision"].as_str() != Some(revision) {
            return Err("Toplu işlem sonrası görünüm değişti. Durumu yeniden oku.".into());
        }
    }
    let readiness = crate::overlay::bridge(path, "observationStatus", json!({}))?;
    if !observation_ready(&readiness, &roster.summary["rosterRevision"]) {
        return Err("Asistan verileri yenilenmeli. Yalnızca okuma ile yeniden yükle.".into());
    }
    for field in ["club", "source", "capturedAt", "playerCount", "gameDate"] {
        if dashboard[field] != roster.summary[field] {
            return Err("Takım analizi başka bir kadroya ait. Load Game ile yeniden oku.".into());
        }
    }
    let mut detail = Value::Null;
    let mut inspection = Value::Null;
    let mut journal = Value::Null;
    let mut view_error = None;
    if let Some(uid) = selection.player.filter(|uid| {
        roster
            .players
            .iter()
            .any(|row| row["id"].as_u64() == Some(*uid))
    }) {
        let params = json!({"id":uid,"capturedAt":roster.summary["capturedAt"],"rosterRevision":roster.summary["rosterRevision"]});
        match crate::overlay::bridge(path, "rosterPlayer", params)
            .and_then(|value| crate::panel_roster::project(value, true))
        {
            Ok(value) => detail = value,
            Err(error) => {
                view_error.get_or_insert(error);
            }
        }
        match crate::overlay::bridge(
            path,
            "gameEdits",
            json!({"action":"journal","playerId":uid}),
        ) {
            Ok(value) => journal = value,
            Err(error) => {
                view_error.get_or_insert(error);
            }
        }
        if policy["editorEnabled"] == true {
            if let Some(field) = selection
                .field
                .as_ref()
                .filter(|field| !private_edit(field) || policy["hiddenInformation"] == true)
            {
                match crate::overlay::bridge(
                    path,
                    "gameEdits",
                    json!({"action":"inspect","playerId":uid,"field":field}),
                ) {
                    Ok(value)
                        if value["context"]["captureRevision"]
                            == roster.summary["rosterRevision"] =>
                    {
                        inspection = value
                    }
                    Ok(_) => {
                        view_error.get_or_insert(
                            "Düzenleme alanı başka bir kadroya ait; yeniden seç.".into(),
                        );
                    }
                    Err(error) => {
                        view_error.get_or_insert(error);
                    }
                }
            }
        }
    }
    let conversation = match crate::overlay::bridge(path, "state", Value::Null) {
        Ok(value) => value,
        Err(error) => {
            view_error.get_or_insert(error);
            Value::Null
        }
    };
    let final_readiness = crate::overlay::bridge(path, "observationStatus", json!({}))?;
    if !observation_ready(&final_readiness, &roster.summary["rosterRevision"]) {
        return Err("Asistan verileri okuma sırasında değişti. Görünümü yeniden oku.".into());
    }
    if policy != workspace_policy(path)? {
        return Err("Bilgi tercihleri okuma sırasında değişti. Load Game ile yeniden oku.".into());
    }
    if rating_revision(path)? != ratings_revision
        || dashboard["ratingsRevision"].as_u64() != Some(ratings_revision)
    {
        return Err("Analiz ağırlıkları okuma sırasında değişti. Görünümü yeniden oku.".into());
    }
    Ok(Loaded {
        roster,
        policy,
        dashboard,
        observed,
        detail,
        conversation,
        inspection,
        journal,
        view_error,
        ratings_revision,
    })
}
fn workspace_response(
    path: &Path,
    purpose: WorkspacePurpose,
    selection: WorkspaceSelection,
) -> Response {
    let mut capture = None;
    let projection = read_workspace(path, &purpose, &selection, &mut capture);
    Response::Workspace(Box::new(WorkspaceReply {
        purpose,
        capture,
        projection,
    }))
}

/// A Load Game action must first obtain a new production capture. An old demo
/// or cached roster is never substituted for a failed live read.
fn load_roster(mut call: impl FnMut(&'static str, Value) -> Result<Value>) -> Result<Roster> {
    // The capture resolves GameCurrentManager/ClubTeam on every click. Pin
    // even the first page to that capture: another import or refresh must not
    // substitute a different club between the capture and the first page.
    let captured = call("captureRoster", Value::Null)?;
    roster_pages(captured, call)
}
fn roster_pages(
    captured: Value,
    mut call: impl FnMut(&'static str, Value) -> Result<Value>,
) -> Result<Roster> {
    let captured = crate::overlay::public_summary(&captured)
        .filter(|summary| {
            summary["source"] == "live"
                && summary["playerCount"]
                    .as_u64()
                    .is_some_and(|count| (1..=MAX_PLAYERS as u64).contains(&count))
        })
        .ok_or("Açık menajerin kulübü doğrulanamadı. Bir kulüp kariyeri yükleyip yeniden dene.")?;
    let mut result: Option<Roster> = None;
    let mut ids = HashSet::new();
    for _ in 0..MAX_PLAYERS.div_ceil(25) {
        let params = match &result {
            None => json!({"capturedAt":captured["capturedAt"]}),
            Some(roster) => {
                json!({"offset":roster.players.len(),"capturedAt":roster.summary["capturedAt"],"rosterRevision":roster.summary["rosterRevision"]})
            }
        };
        let page = crate::panel_roster::project(
            call("rosterPage", crate::panel_roster::page_request(params)?)?,
            false,
        )?;
        let total = page["page"]["total"]
            .as_u64()
            .ok_or("Kadro sayısı okunamadı.")? as usize;
        if page["source"] != "live"
            || total == 0
            || total > MAX_PLAYERS
            || page["playerCount"].as_u64() != Some(total as u64)
        {
            return Err("Açık kariyerin doğrulanmış kadrosu alınamadı.".into());
        }
        for field in ["club", "source", "capturedAt", "playerCount", "gameDate"] {
            if captured[field] != page[field] {
                return Err(
                    "Yönetilen kulüp veya kariyer okuma sırasında değişti. Load Game ile yeniden oku."
                        .into(),
                );
            }
        }
        if let Some(roster) = &result {
            for field in [
                "club",
                "source",
                "capturedAt",
                "rosterRevision",
                "playerCount",
            ] {
                if roster.summary[field] != page[field] {
                    return Err(
                        "Okuma sırasında kariyer veya kadro değişti. Load Game ile yeniden oku."
                            .into(),
                    );
                }
            }
        }
        let roster = result.get_or_insert_with(|| Roster {
            summary: crate::overlay::public_summary(&page).unwrap_or(Value::Null),
            players: Vec::new(),
        });
        if page["page"]["offset"].as_u64() != Some(roster.players.len() as u64) {
            return Err("Kadro sayfalarının sırası doğrulanamadı.".into());
        }
        let players = page["page"]["players"]
            .as_array()
            .ok_or("Oyuncu listesi okunamadı.")?;
        if players.is_empty() || roster.players.len() + players.len() > total {
            return Err("Kadro listesi eksik veya tutarsız.".into());
        }
        for player in players {
            if !ids.insert(player["id"].as_u64().ok_or("Oyuncu kimliği okunamadı.")?) {
                return Err("Kadroda yinelenen oyuncu kimliği var.".into());
            }
            roster.players.push(player.clone());
        }
        if roster.players.len() == total {
            return result.ok_or("Kadro okunamadı.".into());
        }
    }
    Err("Kadro okuma sınırı aşıldı.".into())
}

/// All method targets are fixed in code and resolved against full signatures.
/// Style values are produced by Unity's own conversion methods, not fabricated
/// C layouts. Enum names are parsed by the shipped runtime.
#[derive(Clone, Copy, PartialEq)]
struct NativeAppearance {
    scale: f32,
    compact: bool,
    contrast: bool,
}
impl Default for NativeAppearance {
    fn default() -> Self {
        Self {
            scale: 1.0,
            compact: false,
            contrast: false,
        }
    }
}
impl NativeAppearance {
    fn from_value(value: &Value) -> Result<Self> {
        let scale = value["textScale"]
            .as_f64()
            .filter(|scale| [1.0, 1.15, 1.3].contains(scale))
            .ok_or("Yazı boyutu doğrulanamadı.")? as f32;
        let compact = match value["rowDensity"].as_str() {
            Some("normal") => false,
            Some("compact") => true,
            _ => return Err("Satır aralığı doğrulanamadı.".into()),
        };
        let contrast = value["highContrast"]
            .as_bool()
            .ok_or("Kontrast tercihi doğrulanamadı.")?;
        if value["revision"].as_u64().is_none() {
            return Err("Görünüm sürümü doğrulanamadı.".into());
        }
        Ok(Self {
            scale,
            compact,
            contrast,
        })
    }
    fn number(self, property: &str, value: f32, length: bool) -> f32 {
        if !length {
            return value;
        }
        let density = if self.compact { 0.85 } else { 1.0 };
        let factor = match property {
            "fontSize" | "width" | "minWidth" | "maxWidth" | "paddingLeft" | "paddingRight"
            | "marginLeft" | "marginRight" => self.scale,
            "height" | "minHeight" | "maxHeight" => {
                self.scale * if value <= 80.0 { density } else { 1.0 }
            }
            "paddingTop" | "paddingBottom" | "marginTop" | "marginBottom" => self.scale * density,
            _ => 1.0,
        };
        value * factor
    }
    fn color(self, property: &str, hsv: [f32; 3]) -> [f32; 3] {
        if !self.contrast {
            return hsv;
        }
        match property {
            "color" => [0.0, 0.0, 1.0],
            "backgroundColor" => [0.0, 0.0, if hsv[2] < 0.18 { 0.035 } else { 0.15 }],
            _ => hsv,
        }
    }
}
#[derive(Clone)]
struct OwnedStyles {
    object_key: usize,
    numbers: HashMap<String, (f32, bool)>,
    colors: HashMap<String, [f32; 3]>,
}
struct Ui {
    methods: HashMap<String, P>,
    classes: HashMap<String, P>,
    appearance: NativeAppearance,
    owned: HashMap<usize, OwnedStyles>,
    owned_objects: HashMap<usize, usize>,
}
impl Ui {
    fn new() -> Self {
        Self {
            methods: HashMap::new(),
            classes: HashMap::new(),
            appearance: NativeAppearance::default(),
            owned: HashMap::new(),
            owned_objects: HashMap::new(),
        }
    }
    fn register_owned(&mut self, object: P, handle: usize) {
        let key = object as usize;
        if self.owned_objects.contains_key(&key) {
            return;
        }
        self.owned_objects.insert(key, handle);
        self.owned.insert(
            handle,
            OwnedStyles {
                object_key: key,
                numbers: HashMap::new(),
                colors: HashMap::new(),
            },
        );
    }
    fn forget_owned(&mut self, handle: usize) {
        if let Some(styles) = self.owned.remove(&handle) {
            if self.owned_objects.get(&styles.object_key) == Some(&handle) {
                self.owned_objects.remove(&styles.object_key);
            }
        }
    }
    fn apply_appearance(
        &mut self,
        r: &mut MainRuntime,
        appearance: NativeAppearance,
    ) -> Result<()> {
        self.appearance = appearance;
        let entries: Vec<_> = self
            .owned
            .iter()
            .map(|(handle, styles)| (*handle, styles.clone()))
            .collect();
        for (handle, styles) in entries {
            let object = r.object(handle)?;
            for (property, (value, length)) in styles.numbers {
                self.number_raw(
                    r,
                    object,
                    &property,
                    appearance.number(&property, value, length),
                    length,
                )?;
            }
            for (property, color) in styles.colors {
                self.color_raw(r, object, &property, appearance.color(&property, color))?;
            }
        }
        Ok(())
    }
    fn class(&mut self, r: &MainRuntime, image: &str, name: &str) -> Result<P> {
        let key = format!("{image}/{name}");
        if let Some(value) = self.classes.get(&key) {
            return Ok(*value);
        }
        let value = r.class(image, name)?;
        self.classes.insert(key, value);
        Ok(value)
    }
    fn method(
        &mut self,
        r: &mut MainRuntime,
        class: P,
        name: &str,
        params: &[&str],
        returns: &str,
        static_: bool,
    ) -> Result<P> {
        let key = format!("{class:p}/{name}/{params:?}/{returns}/{static_}");
        if let Some(value) = self.methods.get(&key) {
            return Ok(*value);
        }
        let value = r.exact_method(class, name, params, returns, static_)?;
        self.methods.insert(key, value);
        Ok(value)
    }
    fn element(
        &mut self,
        r: &mut MainRuntime,
        object: P,
        name: &str,
        params: &[&str],
        returns: &str,
        args: &mut [P],
    ) -> Result<P> {
        let class = self.class(r, UI_IMAGE, ELEMENT)?;
        let method = self.method(r, class, name, params, returns, false)?;
        r.invoke(method, object, args)
    }
    fn name(&mut self, r: &mut MainRuntime, object: P) -> Result<String> {
        let value = self.element(r, object, "get_name", &[], "System.String", &mut [])?;
        Ok(r.value(value).as_str().unwrap_or("").to_owned())
    }
    fn named(&mut self, r: &mut MainRuntime, object: P, value: &str) -> Result<()> {
        let text = r.new_string(value)?;
        self.element(
            r,
            object,
            "set_name",
            &["System.String"],
            "System.Void",
            &mut [text],
        )?;
        Ok(())
    }
    fn children(&mut self, r: &mut MainRuntime, object: P) -> Result<Vec<P>> {
        let count = self.element(r, object, "get_childCount", &[], "System.Int32", &mut [])?;
        let count = r
            .value(count)
            .as_u64()
            .filter(|v| *v <= 1024)
            .ok_or("UI child bound exceeded")?;
        (0..count)
            .map(|i| {
                let mut i = i as i32;
                self.element(
                    r,
                    object,
                    "ElementAt",
                    &["System.Int32"],
                    ELEMENT,
                    &mut [(&mut i as *mut i32).cast()],
                )
            })
            .collect()
    }
    fn attached(&mut self, r: &mut MainRuntime, object: P) -> Result<bool> {
        Ok(!self
            .element(
                r,
                object,
                "get_panel",
                &[],
                "UnityEngine.UIElements.IPanel",
                &mut [],
            )?
            .is_null())
    }
    fn add(&mut self, r: &mut MainRuntime, parent: P, child: P) -> Result<()> {
        self.element(r, parent, "Add", &[ELEMENT], "System.Void", &mut [child])?;
        Ok(())
    }
    fn remove(&mut self, r: &mut MainRuntime, object: P) -> Result<()> {
        self.element(
            r,
            object,
            "RemoveFromHierarchy",
            &[],
            "System.Void",
            &mut [],
        )?;
        Ok(())
    }
    fn text(&mut self, r: &mut MainRuntime, object: P, value: &str) -> Result<()> {
        let class = self.class(r, UI_IMAGE, "UnityEngine.UIElements.TextElement")?;
        let method = self.method(
            r,
            class,
            "set_text",
            &["System.String"],
            "System.Void",
            false,
        )?;
        let text = r.new_string(value)?;
        r.invoke(method, object, &mut [text])?;
        Ok(())
    }
    fn enabled(&mut self, r: &mut MainRuntime, object: P, mut enabled: bool) -> Result<()> {
        self.element(
            r,
            object,
            "SetEnabled",
            &["System.Boolean"],
            "System.Void",
            &mut [(&mut enabled as *mut bool).cast()],
        )?;
        Ok(())
    }
    fn style(&mut self, r: &mut MainRuntime, object: P) -> Result<P> {
        self.element(
            r,
            object,
            "get_style",
            &[],
            "UnityEngine.UIElements.IStyle",
            &mut [],
        )
    }
    fn get_style(
        &mut self,
        r: &mut MainRuntime,
        object: P,
        property: &str,
        value_type: &str,
    ) -> Result<P> {
        let style = self.style(r, object)?;
        let class = r.object_class(style);
        let method = self.method(
            r,
            class,
            &format!("UnityEngine.UIElements.IStyle.get_{property}"),
            &[],
            value_type,
            false,
        )?;
        r.invoke(method, style, &mut [])
    }
    fn set_style(
        &mut self,
        r: &mut MainRuntime,
        object: P,
        property: &str,
        value_type: &str,
        value: P,
    ) -> Result<()> {
        let handle = r.retain(value)?;
        let result = (|| {
            let style = self.style(r, object)?;
            let class = r.object_class(style);
            let method = self.method(
                r,
                class,
                &format!("UnityEngine.UIElements.IStyle.set_{property}"),
                &[value_type],
                "System.Void",
                false,
            )?;
            let argument = r.value_argument(r.object(handle)?)?;
            r.invoke(method, style, &mut [argument])?;
            Ok(())
        })();
        let _ = r.release(handle);
        result
    }
    fn number(
        &mut self,
        r: &mut MainRuntime,
        object: P,
        property: &str,
        value: f32,
        length: bool,
    ) -> Result<()> {
        let owned = self.owned_objects.get(&(object as usize)).copied();
        if let Some(styles) = owned.and_then(|handle| self.owned.get_mut(&handle)) {
            styles.numbers.insert(property.into(), (value, length));
        }
        let value = if owned.is_some() {
            self.appearance.number(property, value, length)
        } else {
            value
        };
        self.number_raw(r, object, property, value, length)
    }
    fn number_raw(
        &mut self,
        r: &mut MainRuntime,
        object: P,
        property: &str,
        mut value: f32,
        length: bool,
    ) -> Result<()> {
        let kind = if length {
            "UnityEngine.UIElements.StyleLength"
        } else {
            "UnityEngine.UIElements.StyleFloat"
        };
        let class = self.class(r, UI_IMAGE, kind)?;
        let method = self.method(r, class, "op_Implicit", &["System.Single"], kind, true)?;
        let value = r.invoke(
            method,
            ptr::null_mut(),
            &mut [(&mut value as *mut f32).cast()],
        )?;
        self.set_style(r, object, property, kind, value)
    }
    fn enum_value(
        &mut self,
        r: &mut MainRuntime,
        object: P,
        property: &str,
        enum_name: &str,
        name: &str,
    ) -> Result<P> {
        let enum_type = if enum_name == "TextAnchor" {
            "UnityEngine.TextAnchor".to_owned()
        } else {
            format!("UnityEngine.UIElements.{enum_name}")
        };
        let kind = format!("UnityEngine.UIElements.StyleEnum<{enum_type}>");
        let old = self.get_style(r, object, property, &kind)?;
        let old_handle = r.retain(old)?;
        let result = (|| {
            let class = r.object_class(old);
            let enum_class = self.class(r, enum_image_for(enum_name), &enum_type)?;
            let enum_object = r.type_object(enum_class)?;
            let system_enum = self.class(r, "mscorlib.dll", "System.Enum")?;
            let parse = self.method(
                r,
                system_enum,
                "Parse",
                &["System.Type", "System.String"],
                "System.Object",
                true,
            )?;
            let name = r.new_string(name)?;
            let parsed = r.invoke(parse, ptr::null_mut(), &mut [enum_object, name])?;
            let parsed_handle = r.retain(parsed)?;
            let converted = (|| {
                let method = self.method(r, class, "op_Implicit", &[&enum_type], &kind, true)?;
                let argument = r.value_argument(r.object(parsed_handle)?)?;
                r.invoke(method, ptr::null_mut(), &mut [argument])
            })();
            let _ = r.release(parsed_handle);
            converted
        })();
        let _ = r.release(old_handle);
        result
    }
    fn enumeration(
        &mut self,
        r: &mut MainRuntime,
        object: P,
        property: &str,
        enum_name: &str,
        value: &str,
    ) -> Result<()> {
        let value = self.enum_value(r, object, property, enum_name, value)?;
        self.set_style(
            r,
            object,
            property,
            &if enum_name == "TextAnchor" {
                "UnityEngine.UIElements.StyleEnum<UnityEngine.TextAnchor>".to_owned()
            } else {
                format!("UnityEngine.UIElements.StyleEnum<UnityEngine.UIElements.{enum_name}>")
            },
            value,
        )
    }
    fn color(
        &mut self,
        r: &mut MainRuntime,
        object: P,
        property: &str,
        hsv: [f32; 3],
    ) -> Result<()> {
        let owned = self.owned_objects.get(&(object as usize)).copied();
        if let Some(styles) = owned.and_then(|handle| self.owned.get_mut(&handle)) {
            styles.colors.insert(property.into(), hsv);
        }
        let color = if owned.is_some() {
            self.appearance.color(property, hsv)
        } else {
            hsv
        };
        self.color_raw(r, object, property, color)
    }
    fn color_raw(
        &mut self,
        r: &mut MainRuntime,
        object: P,
        property: &str,
        hsv: [f32; 3],
    ) -> Result<()> {
        let class = self.class(r, "UnityEngine.CoreModule.dll", "UnityEngine.Color")?;
        let method = self.method(
            r,
            class,
            "HSVToRGB",
            &["System.Single", "System.Single", "System.Single"],
            "UnityEngine.Color",
            true,
        )?;
        let [mut h, mut s, mut v] = hsv;
        let color = r.invoke(
            method,
            ptr::null_mut(),
            &mut [
                (&mut h as *mut f32).cast(),
                (&mut s as *mut f32).cast(),
                (&mut v as *mut f32).cast(),
            ],
        )?;
        let handle = r.retain(color)?;
        let result = (|| {
            let class = self.class(r, UI_IMAGE, "UnityEngine.UIElements.StyleColor")?;
            let method = self.method(
                r,
                class,
                "op_Implicit",
                &["UnityEngine.Color"],
                "UnityEngine.UIElements.StyleColor",
                true,
            )?;
            let argument = r.value_argument(r.object(handle)?)?;
            let value = r.invoke(method, ptr::null_mut(), &mut [argument])?;
            self.set_style(
                r,
                object,
                property,
                "UnityEngine.UIElements.StyleColor",
                value,
            )
        })();
        let _ = r.release(handle);
        result
    }
    fn action(&mut self, r: &mut MainRuntime, pointer: usize) -> Result<usize> {
        let action = self.class(r, "mscorlib.dll", "System.Action")?;
        let action_type = r.type_object(action)?;
        let marshal = self.class(r, "mscorlib.dll", "System.Runtime.InteropServices.Marshal")?;
        let method = self.method(
            r,
            marshal,
            "GetDelegateForFunctionPointer",
            &["System.IntPtr", "System.Type"],
            "System.Delegate",
            true,
        )?;
        let mut pointer = pointer;
        let action = r.invoke(
            method,
            ptr::null_mut(),
            &mut [(&mut pointer as *mut usize).cast(), action_type],
        )?;
        if r.class_name(r.object_class(action)) != "System.Action" {
            return Err("UI callback wrapper unavailable".into());
        }
        r.retain(action)
    }
    fn click_handler(
        &mut self,
        r: &mut MainRuntime,
        button: P,
        action: P,
        add: bool,
    ) -> Result<()> {
        let class = self.class(r, UI_IMAGE, "UnityEngine.UIElements.Button")?;
        let name = if add { "add_clicked" } else { "remove_clicked" };
        let method = self.method(r, class, name, &["System.Action"], "System.Void", false)?;
        r.invoke(method, button, &mut [action])?;
        Ok(())
    }
    fn geometry(&mut self, r: &mut MainRuntime, object: P) -> Result<Value> {
        let rect = self.element(
            r,
            object,
            "get_worldBound",
            &[],
            "UnityEngine.Rect",
            &mut [],
        )?;
        let handle = r.retain(rect)?;
        let result = (|| {
            let mut values = Vec::new();
            for field in ["m_XMin", "m_YMin", "m_Width", "m_Height"] {
                let value = r.field(rect, field)?;
                values.push(r.value(value));
            }
            Ok(json!({"x":values[0],"y":values[1],"width":values[2],"height":values[3]}))
        })();
        let _ = r.release(handle);
        result
    }
    fn equal(&mut self, r: &mut MainRuntime, left: P, right: P) -> Result<bool> {
        let class = self.class(r, "mscorlib.dll", "System.Object")?;
        let method = self.method(
            r,
            class,
            "Equals",
            &["System.Object", "System.Object"],
            "System.Boolean",
            true,
        )?;
        let result = r.invoke(method, ptr::null_mut(), &mut [left, right])?;
        r.value(result)
            .as_bool()
            .ok_or("Managed equality result is unavailable".into())
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum AiPurpose {
    Chat,
    Tactics,
    Edits,
}
impl AiPurpose {
    fn next(self, editor: bool) -> Self {
        match self {
            Self::Chat => Self::Tactics,
            Self::Tactics if editor => Self::Edits,
            _ => Self::Chat,
        }
    }
    fn label(self) -> &'static str {
        match self {
            Self::Chat => "İstek: sohbet",
            Self::Tactics => "İstek: taktik dosyası",
            Self::Edits => "İstek: editör taslağı",
        }
    }
    fn send_label(self) -> &'static str {
        match self {
            Self::Chat => "Gönder",
            Self::Tactics => "Taktik dosyası iste",
            Self::Edits => "Editör taslağı iste",
        }
    }
}
#[derive(Clone, Copy, PartialEq, Eq)]
enum AiAction {
    Send,
    TacticSend,
    EditSend,
    Model,
    Catalog,
}
struct AiDraftTurn {
    id: i64,
    scope: String,
    host: String,
}
struct PendingAi {
    id: String,
    scope: String,
    host: String,
    turn: Option<i64>,
    purpose: AiPurpose,
}
struct AiPoll {
    state: Result<Guarded>,
    admission: Option<Result<(Value, String)>>,
}
struct AiWorkspace {
    mode_buttons: Vec<(AiPurpose, usize)>,
    options_open: bool,
    action_receiver: Option<Receiver<Result<Guarded>>>,
    cancel_receiver: Option<Receiver<Result<Guarded>>>,
    action: Option<AiAction>,
    poll_receiver: Option<Receiver<Result<AiPoll>>>,
    polled: Instant,
    failures: u8,
    pending: Option<PendingAi>,
    error: Option<String>,
    cancel_requested: Option<i64>,
    purpose: AiPurpose,
    last_tactic_turn: Option<AiDraftTurn>,
    last_edit_turn: Option<AiDraftTurn>,
    reviewed_edit_turn: Option<AiDraftTurn>,
    edit_review: Value,
    edit_policy: Value,
    edit_review_button: Option<usize>,
    mode_button: Option<usize>,
    tactic_review_button: Option<usize>,
    model_candidate: Option<String>,
    catalog_status: Value,
    feed: Option<usize>,
    feed_handles: Vec<usize>,
    scroll: Option<usize>,
    status: Option<usize>,
    send: Option<usize>,
    stop: Option<usize>,
    model: Option<usize>,
    model_apply: Option<usize>,
    catalog: Option<usize>,
    actual_model: Option<usize>,
    catalog_label: Option<usize>,
    model_scope: String,
    minimum_poll: Instant,
    last_drawn: Value,
    messages_offset: usize,
    saved_scroll: f32,
    follow: bool,
    restore_frames: u8,
    skip_scroll_capture: bool,
}
impl Default for AiWorkspace {
    fn default() -> Self {
        Self {
            mode_buttons: Vec::new(),
            options_open: false,
            action_receiver: None,
            cancel_receiver: None,
            action: None,
            poll_receiver: None,
            polled: Instant::now(),
            failures: 0,
            pending: None,
            error: None,
            cancel_requested: None,
            purpose: AiPurpose::Chat,
            last_tactic_turn: None,
            last_edit_turn: None,
            reviewed_edit_turn: None,
            edit_review: Value::Null,
            edit_policy: Value::Null,
            edit_review_button: None,
            mode_button: None,
            tactic_review_button: None,
            model_candidate: None,
            catalog_status: Value::Null,
            feed: None,
            feed_handles: Vec::new(),
            scroll: None,
            status: None,
            send: None,
            stop: None,
            model: None,
            model_apply: None,
            catalog: None,
            actual_model: None,
            catalog_label: None,
            model_scope: String::new(),
            minimum_poll: Instant::now(),
            last_drawn: Value::Null,
            messages_offset: 0,
            saved_scroll: 0.0,
            follow: true,
            restore_frames: 0,
            skip_scroll_capture: true,
        }
    }
}
#[derive(Clone)]
struct TacticDraftRow {
    choice: Value,
    instruction_label: String,
    option_label: String,
}
#[derive(Clone, Debug, PartialEq, Eq)]
struct PendingTactic {
    id: String,
    direction: String,
    undo_of: Option<String>,
    scope: String,
    host: String,
}
#[derive(Clone, Debug, PartialEq, Eq)]
struct TacticUndo {
    operation: String,
    revision: String,
}
impl TacticUndo {
    fn from_entry(value: &Value, revision: &str) -> Option<Self> {
        let operation = value["undo"]["operationId"].as_str()?;
        if value["direction"] != "apply"
            || value["state"] != "confirmed"
            || !normal_tactic_draft_supported(&value["proposal"])
            || value["operationId"] != operation
            || !valid_batch_id(operation)
            || value["undo"]["captureRevision"].as_str() != Some(revision)
            || !valid_revision(revision)
        {
            return None;
        }
        Some(Self {
            operation: operation.into(),
            revision: revision.into(),
        })
    }
}
struct TacticsWorkspace {
    file_options_open: bool,
    file_index: usize,
    files: Value,
    file_review: Value,
    file_policy: Value,
    file_saved: Value,
    file_turn: Option<AiDraftTurn>,
    catalog: Value,
    snapshot: Value,
    readiness: Value,
    review: Value,
    choices: Vec<TacticDraftRow>,
    explanation: String,
    input: Option<usize>,
    association: usize,
    association_page: usize,
    option_page: usize,
    in_possession: bool,
    reload: bool,
    origin_ai: bool,
    normal_preview: Value,
    normal_policy: Value,
    journal: Value,
    journal_offset: usize,
    journal_reload: bool,
}
impl Default for TacticsWorkspace {
    fn default() -> Self {
        Self {
            file_options_open: false,
            file_index: 0,
            files: Value::Null,
            file_review: Value::Null,
            file_policy: Value::Null,
            file_saved: Value::Null,
            file_turn: None,
            catalog: Value::Null,
            snapshot: Value::Null,
            readiness: Value::Null,
            review: Value::Null,
            choices: Vec::new(),
            explanation: "Manuel taktik taslağı.".into(),
            input: None,
            association: 0,
            association_page: 0,
            option_page: 0,
            in_possession: true,
            reload: true,
            origin_ai: false,
            normal_preview: Value::Null,
            normal_policy: Value::Null,
            journal: Value::Null,
            journal_offset: 0,
            journal_reload: true,
        }
    }
}
impl TacticsWorkspace {
    fn clear_projection(&mut self) {
        self.files = Value::Null;
        self.file_index = 0;
        self.file_review = Value::Null;
        self.file_policy = Value::Null;
        self.file_saved = Value::Null;
        self.file_turn = None;
        self.normal_preview = Value::Null;
        self.normal_policy = Value::Null;
        self.journal = Value::Null;
        self.journal_reload = true;
        self.catalog = Value::Null;
        self.snapshot = Value::Null;
        self.readiness = Value::Null;
        self.review = Value::Null;
        self.input = None;
        self.reload = true;
    }
}
#[derive(Clone, Copy)]
enum TemplateReply {
    List,
    Saved,
    Deleted,
    Preview,
}
struct TemplateStaging {
    origin: PlanOrigin,
    items: Vec<Value>,
    revision: String,
    policy: Value,
    index: usize,
    total: usize,
    added: usize,
    unchanged: usize,
    active: bool,
    message: Option<String>,
}
#[derive(Clone, Copy, PartialEq, Eq)]
enum PlanOrigin {
    Templates,
    AiEdits,
}
struct TemplatesWorkspace {
    list: Value,
    selected: Option<String>,
    values: Vec<Value>,
    clone_fields: Vec<String>,
    targets: Vec<u64>,
    source: Option<u64>,
    form: HashMap<String, String>,
    inputs: HashMap<String, usize>,
    csv: String,
    csv_input: Option<usize>,
    field: String,
    picker: bool,
    field_offset: usize,
    player_offset: usize,
    list_offset: usize,
    tab: usize,
    target_picker: bool,
    preview: Value,
    staging: Option<TemplateStaging>,
    reload: bool,
}
impl Default for TemplatesWorkspace {
    fn default() -> Self {
        Self {
            list: Value::Null,
            selected: None,
            values: Vec::new(),
            clone_fields: Vec::new(),
            targets: Vec::new(),
            source: None,
            form: HashMap::from([("category".into(), "Oyuncu".into())]),
            inputs: HashMap::new(),
            csv: "playerId,field,unit,value".into(),
            csv_input: None,
            field: "conditionPercent".into(),
            picker: false,
            field_offset: 0,
            player_offset: 0,
            list_offset: 0,
            tab: 0,
            target_picker: true,
            preview: Value::Null,
            staging: None,
            reload: true,
        }
    }
}
impl TemplatesWorkspace {
    fn clear_projection(&mut self) {
        self.list = Value::Null;
        self.preview = Value::Null;
        self.inputs.clear();
        self.csv_input = None;
        self.reload = true;
        if let Some(stage) = self.staging.as_mut() {
            stage.active = false;
            stage.items.clear();
            stage.message=Some("Çalışma alanı yenilendi. Kalanları yeni önizlemeden incele; sepete eklenenler korunuyor.".into());
        }
    }
    fn revoke_private(&mut self) {
        self.values
            .retain(|item| !private_edit(item["field"].as_str().unwrap_or("")));
        self.clone_fields.retain(|key| !private_edit(key));
        self.csv = "playerId,field,unit,value".into();
        self.form.clear();
        self.form.insert("category".into(), "Oyuncu".into());
        self.selected = None;
        if private_edit(&self.field) {
            self.field = "conditionPercent".into();
        }
    }
}
struct Hidden {
    element: usize,
    display: usize,
    owned_display: usize,
}
#[derive(Clone, Copy, PartialEq, Eq)]
enum AppearanceAction {
    Read,
    Save,
    Reset,
}
struct AppearanceReply {
    value: Value,
    host: String,
    action: AppearanceAction,
}
#[derive(Default)]
struct AppearanceWidgets {
    status: Option<usize>,
    scale: Option<usize>,
    density: Option<usize>,
    contrast: Option<usize>,
    save: Option<usize>,
    reset: Option<usize>,
    read: Option<usize>,
    restore: Option<usize>,
}
#[derive(Default)]
struct AppearanceWorkspace {
    settings: Value,
    draft: NativeAppearance,
    draft_revision: Option<u64>,
    dirty: bool,
    uncertain: bool,
    receiver: Option<Receiver<Result<AppearanceReply>>>,
    host: String,
    minimum_revision: u64,
    reload: bool,
    notice: Option<String>,
    widgets: AppearanceWidgets,
}
#[derive(Clone, Copy, PartialEq, Eq)]
enum ReportKindUi {
    Fitness,
    SquadSummary,
}
impl ReportKindUi {
    fn key(self) -> &'static str {
        match self {
            Self::Fitness => "fitness",
            Self::SquadSummary => "squadSummary",
        }
    }
    fn label(self) -> &'static str {
        match self {
            Self::Fitness => "Kondisyon ve sakatlık gözlemi",
            Self::SquadSummary => "Kadro özeti",
        }
    }
    fn parse(value: &Value) -> Result<Self> {
        match value.as_str() {
            Some("fitness") => Ok(Self::Fitness),
            Some("squadSummary") => Ok(Self::SquadSummary),
            _ => Err("Rapor türü doğrulanamadı.".into()),
        }
    }
}
#[derive(Clone)]
struct ReportDraft {
    id: String,
    revision: u64,
    name: String,
    kind: ReportKindUi,
    interval: u16,
    enabled: bool,
}
struct ReportPending {
    id: String,
    revision: u64,
    policy: Value,
    resolved: bool,
}
#[derive(Clone)]
enum ReportCall {
    Read,
    Write { id: String, revision: u64 },
    Recover { id: String, revision: u64 },
}
#[derive(Default)]
struct ReportsWorkspace {
    active: bool,
    workspace: Value,
    policy: Value,
    draft: Option<ReportDraft>,
    input: Option<usize>,
    pending: Option<ReportPending>,
    selected_report: Option<String>,
    offset: usize,
    reload: bool,
    notice: Option<String>,
    delete_armed: bool,
}
impl ReportsWorkspace {
    fn clear_projection(&mut self) {
        self.workspace = Value::Null;
        self.policy = Value::Null;
        self.input = None;
        self.selected_report = None;
        self.reload = true;
        self.delete_armed = false;
    }
}
struct RatingDraft {
    revision: u64,
    weights: HashMap<String, String>,
}
enum RatingAction {
    Read,
    Role(String),
    Criteria,
    Reset,
}
#[derive(Default)]
struct RatingsWorkspace {
    settings: Value,
    selected: Option<String>,
    drafts: HashMap<String, RatingDraft>,
    penalty: Option<(u64, String)>,
    inputs: HashMap<String, usize>,
    role_offset: usize,
    weight_offset: usize,
    uncertain: bool,
    reload: bool,
    notice: Option<String>,
}
impl RatingsWorkspace {
    fn roles(&self) -> Vec<Value> {
        self.settings["roles"]
            .as_array()
            .cloned()
            .unwrap_or_default()
    }
    fn current_role(&self) -> Option<Value> {
        self.roles()
            .into_iter()
            .find(|role| role["id"].as_str() == self.selected.as_deref())
    }
    fn reset_selected_draft(&mut self) -> Result<()> {
        let role = self.current_role().ok_or("Önce bir analiz rolü seç.")?;
        let revision = self.settings["revision"]
            .as_u64()
            .ok_or("Analiz ayarlarını yeniden oku.")?;
        let id = role["id"]
            .as_str()
            .ok_or("Analiz rolü doğrulanamadı.")?
            .to_owned();
        let mut weights: HashMap<String, String> = ATTRIBUTES
            .iter()
            .map(|key| ((*key).into(), "0".into()))
            .collect();
        for weight in role["weights"].as_array().into_iter().flatten() {
            let key = weight["attribute"]
                .as_str()
                .ok_or("Özellik ağırlığı doğrulanamadı.")?;
            weights.insert(
                key.into(),
                weight["weight"]
                    .as_u64()
                    .ok_or("Özellik ağırlığı doğrulanamadı.")?
                    .to_string(),
            );
        }
        self.drafts.insert(id, RatingDraft { revision, weights });
        Ok(())
    }
    fn install(&mut self, settings: Value) -> Result<()> {
        validate_rating_settings(&settings)?;
        self.settings = settings;
        let roles = self.roles();
        if !roles
            .iter()
            .any(|role| role["id"].as_str() == self.selected.as_deref())
        {
            self.selected = roles
                .first()
                .and_then(|role| role["id"].as_str())
                .map(str::to_owned);
        }
        if self
            .selected
            .as_ref()
            .is_some_and(|id| !self.drafts.contains_key(id))
        {
            self.reset_selected_draft()?;
        }
        if self.penalty.is_none() {
            self.penalty = Some((
                self.settings["revision"].as_u64().unwrap_or(0),
                self.settings["conditionPenalty"].to_string(),
            ));
        }
        self.role_offset = self.role_offset.min(roles.len().saturating_sub(1) / 8 * 8);
        self.uncertain = false;
        self.reload = false;
        Ok(())
    }
}
fn validate_rating_settings(value: &Value) -> Result<()> {
    let attributes = value["attributes"]
        .as_array()
        .filter(|v| v.len() == ATTRIBUTES.len())
        .ok_or("Analiz özellikleri doğrulanamadı.")?;
    let keys: HashSet<_> = attributes.iter().filter_map(Value::as_str).collect();
    if keys.len() != ATTRIBUTES.len()
        || ATTRIBUTES.iter().any(|key| !keys.contains(key))
        || value["revision"].as_u64().is_none()
        || value["conditionPenalty"].as_u64().is_none_or(|v| v > 100)
        || value["minimumCoverage"] != 70
    {
        return Err("Analiz ayarları doğrulanamadı.".into());
    }
    let roles = value["roles"]
        .as_array()
        .filter(|v| !v.is_empty() && v.len() <= 64)
        .ok_or("Analiz rolleri doğrulanamadı.")?;
    let mut ids = HashSet::new();
    for role in roles {
        let id = role["id"]
            .as_str()
            .filter(|v| !v.is_empty() && v.len() <= 100 && !v.chars().any(char::is_control))
            .ok_or("Analiz rolü doğrulanamadı.")?;
        if !ids.insert(id)
            || role["name"]
                .as_str()
                .is_none_or(|v| v.is_empty() || v.len() > 160 || v.chars().any(char::is_control))
            || role["custom"].as_bool().is_none()
        {
            return Err("Analiz rolü doğrulanamadı.".into());
        }
        let weights = role["weights"]
            .as_array()
            .filter(|v| !v.is_empty() && v.len() <= 49)
            .ok_or("Rol ağırlıkları doğrulanamadı.")?;
        let mut seen = HashSet::new();
        for weight in weights {
            let key = weight["attribute"]
                .as_str()
                .filter(|key| ATTRIBUTES.contains(key))
                .ok_or("Rol özelliği doğrulanamadı.")?;
            if !seen.insert(key)
                || weight["weight"]
                    .as_u64()
                    .is_none_or(|v| !(1..=100).contains(&v))
            {
                return Err("Rol ağırlığı doğrulanamadı.".into());
            }
        }
    }
    Ok(())
}
fn rating_draft_values(weights: &HashMap<String, String>) -> Result<Vec<Value>> {
    if weights.len() != 49
        || weights
            .keys()
            .any(|key| !ATTRIBUTES.contains(&key.as_str()))
    {
        return Err("Rol taslağı yalnızca 49 gözlenen genel özelliği içerebilir.".into());
    }
    let mut positive = false;
    let mut result = Vec::with_capacity(49);
    for key in ATTRIBUTES {
        let weight = weights
            .get(*key)
            .ok_or("Rol taslağı eksik.")?
            .trim()
            .parse::<u8>()
            .ok()
            .filter(|v| *v <= 100)
            .ok_or("Özellik ağırlıkları 0–100 arasında tam sayı olmalı.")?;
        positive |= weight > 0;
        result.push(json!({"attribute":key,"weight":weight}));
    }
    if !positive {
        return Err("En az bir özellik için sıfırdan büyük ağırlık yaz.".into());
    }
    Ok(result)
}
fn validate_quick_query(query: &str) -> Result<()> {
    if query.len() > 512 || query.chars().any(char::is_control) {
        return Err(
            "Hızlı arama en fazla 512 bayt olabilir; satır sonu ve kontrol karakteri içeremez."
                .into(),
        );
    }
    Ok(())
}
fn validate_quick_tools(history: &Value, help: &Value, hidden: bool) -> Result<()> {
    let entries = history["entries"]
        .as_array()
        .filter(|v| v.len() <= 20)
        .ok_or("Arama geçmişi doğrulanamadı.")?;
    if history["scope"] != "currentRoster"
        || help["scope"] != "currentRoster"
        || help["maxBytes"] != 512
        || help["maxTerms"] != 24
    {
        return Err("Arama kapsamı doğrulanamadı.".into());
    }
    for entry in entries {
        validate_quick_query(
            entry["query"]
                .as_str()
                .ok_or("Arama geçmişi doğrulanamadı.")?,
        )?;
        if entry["private"].as_bool().is_none() || (!hidden && entry["private"] == true) {
            return Err("Arama geçmişi mevcut bilgi tercihine uygun değil.".into());
        }
    }
    for key in ["usage", "examples"] {
        let values = help[key]
            .as_array()
            .filter(|v| v.len() <= 24)
            .ok_or("Arama rehberi doğrulanamadı.")?;
        for value in values {
            let text = value
                .as_str()
                .filter(|v| !v.is_empty() && v.len() <= 1000)
                .ok_or("Arama rehberi doğrulanamadı.")?;
            if key == "examples" {
                validate_quick_query(text)?;
            }
        }
    }
    Ok(())
}
fn brief_query(query: &str) -> String {
    let mut result: String = query.chars().take(100).collect();
    if query.chars().count() > 100 {
        result.push('…');
    }
    result
}
fn validate_export_options(value: &Value) -> Result<()> {
    let columns = value["columns"]
        .as_array()
        .filter(|rows| !rows.is_empty() && rows.len() <= 143)
        .ok_or("Dışa aktarma alanları doğrulanamadı.")?;
    if value["scope"] != "currentRoster"
        || value["maxColumns"] != 143
        || value["maxPlayers"] != 5000
    {
        return Err("Dışa aktarma kapsamı doğrulanamadı.".into());
    }
    let mut seen = HashSet::new();
    for column in columns {
        let key = column["key"]
            .as_str()
            .filter(|key| !key.is_empty() && key.len() <= 128 && !key.chars().any(char::is_control))
            .ok_or("Dışa aktarma alanı doğrulanamadı.")?;
        if !seen.insert(key)
            || column["private"].as_bool().is_none()
            || column["label"].as_str().is_none_or(|label| {
                label.is_empty() || label.len() > 200 || label.chars().any(char::is_control)
            })
        {
            return Err("Dışa aktarma alanı doğrulanamadı.".into());
        }
    }
    Ok(())
}
fn own_list_file_name(name: &str) -> bool {
    let b = name.as_bytes();
    b.len() == 48
        && name.starts_with("FM27-Liste-")
        && name.ends_with(".json")
        && b[11..19].iter().all(u8::is_ascii_digit)
        && b[19] == b'-'
        && b[20..26].iter().all(u8::is_ascii_digit)
        && b[26] == b'-'
        && b[27..43]
            .iter()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(b))
}
fn digest_string(value: &Value) -> bool {
    value.as_str().is_some_and(|s| {
        s.len() == 64
            && s.bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    })
}
fn validate_list_workspace(value: &Value, revision: &str) -> Result<()> {
    let lists = value["lists"]
        .as_array()
        .filter(|rows| rows.len() <= 20)
        .ok_or("Liste özetleri doğrulanamadı.")?;
    if value["scope"] != "currentRoster" || value["rosterRevision"] != revision {
        return Err("Liste çalışma alanı doğrulanamadı.".into());
    }
    let mut ids = HashSet::new();
    for list in lists {
        let id = list["id"]
            .as_i64()
            .filter(|id| *id > 0)
            .ok_or("Liste kimliği doğrulanamadı.")?;
        let total = list["total"]
            .as_u64()
            .filter(|n| *n <= 5000)
            .ok_or("Liste toplamı doğrulanamadı.")?;
        if !ids.insert(id)
            || list["available"].as_u64().is_none_or(|n| n > total)
            || list["name"]
                .as_str()
                .is_none_or(|s| s.is_empty() || s.len() > 240 || s.chars().any(char::is_control))
        {
            return Err("Liste özeti doğrulanamadı.".into());
        }
    }
    if let Some(id) = value["selectedListId"].as_i64() {
        let summary = lists
            .iter()
            .find(|list| list["id"] == id)
            .ok_or("Seçili liste doğrulanamadı.")?;
        let page = &value["page"];
        let entries = page["entries"]
            .as_array()
            .filter(|rows| rows.len() <= 25)
            .ok_or("Liste sayfası doğrulanamadı.")?;
        let total = page["total"]
            .as_u64()
            .filter(|n| *n <= 5000)
            .ok_or("Liste sayfası toplamı doğrulanamadı.")?;
        let offset = page["offset"]
            .as_u64()
            .filter(|n| *n <= total && *n % 25 == 0)
            .ok_or("Liste sayfası konumu doğrulanamadı.")?;
        if page["listId"] != id
            || page["total"] != summary["total"]
            || entries.len() as u64 != 25.min(total - offset)
        {
            return Err("Liste sayfası seçili özetle eşleşmiyor.".into());
        }
        let mut seen = HashSet::new();
        for row in entries {
            if row["playerId"]
                .as_u64()
                .is_none_or(|id| id == 0 || id > u32::MAX as u64 || !seen.insert(id))
                || row["name"].as_str().is_none_or(|name| {
                    name.is_empty() || name.len() > 400 || name.chars().any(char::is_control)
                })
                || row["available"].as_bool().is_none()
            {
                return Err("Liste üyesi doğrulanamadı.".into());
            }
        }
    } else if !lists.is_empty() || !value["page"].is_null() {
        return Err("Liste seçimi doğrulanamadı.".into());
    }
    Ok(())
}
fn validate_list_file_preview(value: &Value, revision: &str) -> Result<()> {
    let total = value["total"]
        .as_u64()
        .filter(|n| *n <= 5000)
        .ok_or("Dosya üye sayısı doğrulanamadı.")?;
    let offset = value["offset"]
        .as_u64()
        .filter(|n| *n <= total && *n % 25 == 0)
        .ok_or("Dosya sayfası doğrulanamadı.")?;
    let items = value["items"]
        .as_array()
        .filter(|rows| rows.len() <= 25 && rows.len() as u64 == 25.min(total - offset))
        .ok_or("Dosya önizleme sayfası doğrulanamadı.")?;
    let matched = value["matched"]
        .as_u64()
        .ok_or("Eşleşme sayısı doğrulanamadı.")?;
    let absent = value["absent"]
        .as_u64()
        .ok_or("Eşleşme sayısı doğrulanamadı.")?;
    let mismatch = value["nameMismatch"]
        .as_u64()
        .ok_or("Eşleşme sayısı doğrulanamadı.")?;
    if value["scope"] != "currentRoster"
        || value["rosterRevision"] != revision
        || value["maxBytes"] != 3 * 1024 * 1024
        || value["maxEntries"] != 5000
        || value["requiresMatchedOnlyConfirmation"] != true
        || value["canImport"].as_bool() != Some(matched > 0)
        || matched > total
        || absent > total
        || mismatch > total
        || matched + absent + mismatch != total
        || !digest_string(&value["sha256"])
        || value["fileName"]
            .as_str()
            .is_none_or(|name| !own_list_file_name(name))
        || value["byteCount"]
            .as_u64()
            .is_none_or(|n| n > 3 * 1024 * 1024)
    {
        return Err("Dosya önizleme kapsamı doğrulanamadı.".into());
    }
    let mut page = value.clone();
    page["total"] = json!(items.len());
    page["maxBytes"] = json!(7168);
    page["maxEntries"] = json!(128);
    for (key, state) in [
        ("matched", "matched"),
        ("absent", "absent"),
        ("nameMismatch", "nameMismatch"),
    ] {
        page[key] = json!(items.iter().filter(|row| row["state"] == state).count());
    }
    page["canImport"] = json!(page["matched"].as_u64().unwrap_or(0) > 0);
    validate_list_preview(&page, revision)
}
fn validate_list_preview(value: &Value, revision: &str) -> Result<()> {
    let items = value["items"]
        .as_array()
        .filter(|items| items.len() <= 128)
        .ok_or("Liste eşleşme önizlemesi doğrulanamadı.")?;
    if value["scope"] != "currentRoster"
        || value["rosterRevision"] != revision
        || value["maxBytes"] != 7168
        || value["maxEntries"] != 128
        || value["requiresMatchedOnlyConfirmation"] != true
        || value["total"].as_u64() != Some(items.len() as u64)
    {
        return Err("Liste eşleşme kapsamı doğrulanamadı.".into());
    }
    let mut counts = [0usize; 3];
    let mut ids = HashSet::new();
    for row in items {
        let id = row["playerId"]
            .as_u64()
            .filter(|id| *id > 0 && *id <= u32::MAX as u64)
            .ok_or("Liste oyuncu kimliği doğrulanamadı.")?;
        if !ids.insert(id)
            || row["sourceName"].as_str().is_none_or(|name| {
                name.is_empty() || name.len() > 400 || name.chars().any(char::is_control)
            })
        {
            return Err("Liste oyuncu referansı doğrulanamadı.".into());
        }
        let current = row["currentName"].as_str();
        if current.is_some_and(|name| {
            name.is_empty() || name.len() > 400 || name.chars().any(char::is_control)
        }) {
            return Err("Güncel oyuncu adı doğrulanamadı.".into());
        }
        match row["state"].as_str() {
            Some("matched") if row["sourceName"].as_str() == current => counts[0] += 1,
            Some("absent") if row["currentName"].is_null() => counts[1] += 1,
            Some("nameMismatch") if current.is_some() && row["sourceName"].as_str() != current => {
                counts[2] += 1
            }
            _ => return Err("Liste eşleşme durumu doğrulanamadı.".into()),
        };
    }
    if value["matched"].as_u64() != Some(counts[0] as u64)
        || value["absent"].as_u64() != Some(counts[1] as u64)
        || value["nameMismatch"].as_u64() != Some(counts[2] as u64)
        || value["canImport"].as_bool() != Some(counts[0] > 0)
    {
        return Err("Liste eşleşme sayıları doğrulanamadı.".into());
    }
    Ok(())
}
struct State {
    runtime: MainRuntime,
    ui: Ui,
    handles: Vec<usize>,
    row_handles: Vec<usize>,
    hidden: Vec<Hidden>,
    navigation: Vec<usize>,
    close_action: usize,
    load_action: usize,
    body: Option<usize>,
    page: Option<usize>,
    title: Option<usize>,
    chrome_context: Option<usize>,
    chrome_policy: Option<usize>,
    rail_buttons: Vec<(Screen, usize)>,
    message: Option<usize>,
    rows: Option<usize>,
    scroll: Option<usize>,
    saved_scroll: f32,
    restore_scroll_frames: u8,
    load_button: Option<usize>,
    receiver: Option<Receiver<Result<Response>>>,
    receiver_kind: PendingKind,
    policy_receiver: Option<Receiver<Result<(Value, Value, Instant)>>>,
    policy_observed: Instant,
    visibility_barrier: Option<Instant>,
    retired_hosts: HashSet<String>,
    confirmed_capture: Option<ConfirmedCapture>,
    refresh_required: bool,
    completion_notice: Option<String>,
    completion_batch_counts: Option<(u64, u64)>,
    completion_confirmed: bool,
    inspection_field: Option<String>,
    attribute_picker: bool,
    position_picker: bool,
    reputation_picker: bool,
    preferred_moves_picker: bool,
    preferred_moves_page: usize,
    drafts: Vec<CartDraft>,
    draft_policy: Value,
    batch_id: Option<String>,
    batch: Value,
    batch_policy: Value,
    batch_labels: Vec<String>,
    batch_active: bool,
    batch_failures: u8,
    batch_polled: Instant,
    local: LocalWorkspace,
    finance: FinanceWorkspace,
    staff: StaffWorkspace,
    pending_staff: Option<PendingStaff>,
    refresh_projection: bool,
    context_verified: bool,
    resume_needed: bool,
    resume_receiver: Option<Receiver<Result<(Value, Instant)>>>,
    resumes: u64,
    resume_started: Option<Instant>,
    last_resume_millis: Option<u64>,
    roster: Option<Roster>,
    actions: HashMap<usize, usize>,
    navigation_state: Navigation,
    policy: Value,
    policy_authority: Value,
    dashboard: Value,
    conversation: Value,
    ai: AiWorkspace,
    tactics: TacticsWorkspace,
    pending_tactic: Option<PendingTactic>,
    tactic_notice: Option<String>,
    tactic_publication: bool,
    templates: TemplatesWorkspace,
    ratings: RatingsWorkspace,
    minimum_ratings_revision: u64,
    ratings_projection_ready: bool,
    appearance: AppearanceWorkspace,
    reports: ReportsWorkspace,
    detail: Value,
    selected: Option<u64>,
    clipboard_notice: Option<(u64, String, String)>,
    offset: usize,
    chat_input: Option<usize>,
    policy_checked: Instant,
    inspection: Value,
    edit_input: Option<usize>,
    edit_input_key: Value,
    edit_draft: Option<(Value, String)>,
    last_operation: Option<UndoToken>,
    last_receipt: Value,
    chat_draft: String,
    journal: Value,
    opens: u64,
    load_clicks: u64,
    loads: u64,
    exclusive_input_owned: bool,
    stage: String,
    error: Option<String>,
}
impl State {
    fn new(config: &Config) -> Result<Self> {
        let mut runtime = MainRuntime::borrow(&config.assembly)?;
        let mut ui = Ui::new();
        let close_action = ui.action(&mut runtime, close_clicked as *const () as usize)?;
        let load_action = ui.action(&mut runtime, load_clicked as *const () as usize)?;
        Ok(Self {
            runtime,
            ui,
            handles: Vec::new(),
            row_handles: Vec::new(),
            hidden: Vec::new(),
            navigation: Vec::new(),
            close_action,
            load_action,
            body: None,
            page: None,
            title: None,
            chrome_context: None,
            chrome_policy: None,
            rail_buttons: Vec::new(),
            message: None,
            rows: None,
            scroll: None,
            saved_scroll: 0.0,
            restore_scroll_frames: 0,
            load_button: None,
            receiver: None,
            receiver_kind: PendingKind::Read,
            policy_receiver: None,
            policy_observed: Instant::now(),
            visibility_barrier: None,
            retired_hosts: HashSet::new(),
            confirmed_capture: None,
            refresh_required: false,
            completion_notice: None,
            completion_batch_counts: None,
            completion_confirmed: false,
            inspection_field: None,
            attribute_picker: false,
            position_picker: false,
            reputation_picker: false,
            preferred_moves_picker: false,
            preferred_moves_page: 0,
            drafts: Vec::new(),
            draft_policy: Value::Null,
            batch_id: None,
            batch: Value::Null,
            batch_policy: Value::Null,
            batch_labels: Vec::new(),
            batch_active: false,
            batch_failures: 0,
            batch_polled: Instant::now(),
            local: LocalWorkspace::default(),
            finance: FinanceWorkspace::default(),
            staff: StaffWorkspace::default(),
            pending_staff: None,
            refresh_projection: false,
            context_verified: false,
            resume_needed: false,
            resume_receiver: None,
            resumes: 0,
            resume_started: None,
            last_resume_millis: None,
            roster: None,
            actions: HashMap::new(),
            navigation_state: Navigation::default(),
            policy: Value::Null,
            policy_authority: Value::Null,
            dashboard: Value::Null,
            conversation: Value::Null,
            ai: AiWorkspace::default(),
            tactics: TacticsWorkspace::default(),
            pending_tactic: None,
            tactic_notice: None,
            tactic_publication: false,
            templates: TemplatesWorkspace::default(),
            ratings: RatingsWorkspace::default(),
            minimum_ratings_revision: 0,
            ratings_projection_ready: true,
            reports: ReportsWorkspace {
                reload: true,
                ..Default::default()
            },
            appearance: AppearanceWorkspace {
                reload: true,
                ..Default::default()
            },
            detail: Value::Null,
            selected: None,
            clipboard_notice: None,
            offset: 0,
            chat_input: None,
            policy_checked: Instant::now(),
            inspection: Value::Null,
            edit_input: None,
            edit_input_key: Value::Null,
            edit_draft: None,
            last_operation: None,
            last_receipt: Value::Null,
            chat_draft: String::new(),
            journal: Value::Null,
            opens: 0,
            load_clicks: 0,
            loads: 0,
            exclusive_input_owned: false,
            stage: "ready".into(),
            error: None,
        })
    }
    fn keep(&mut self, object: P) -> Result<usize> {
        let handle = self.runtime.retain(object)?;
        self.handles.push(handle);
        Ok(handle)
    }
    fn keep_owned(&mut self, object: P) -> Result<usize> {
        let handle = self.keep(object)?;
        self.ui.register_owned(object, handle);
        Ok(handle)
    }
    fn create(&mut self, name: &str, parent: Option<P>) -> Result<P> {
        let class = self.ui.class(&self.runtime, UI_IMAGE, name)?;
        let object = self.runtime.new_object(class)?;
        let handle = self.keep(object)?;
        let ctor = self
            .ui
            .method(&mut self.runtime, class, ".ctor", &[], "System.Void", false)?;
        self.runtime.invoke(ctor, object, &mut [])?;
        self.ui.register_owned(object, handle);
        if let Some(parent) = parent {
            self.ui.add(&mut self.runtime, parent, object)?;
        }
        Ok(object)
    }
    fn label(&mut self, parent: P, text: &str) -> Result<P> {
        let label = self.create("UnityEngine.UIElements.Label", Some(parent))?;
        self.ui.text(&mut self.runtime, label, text)?;
        self.ui
            .number(&mut self.runtime, label, "fontSize", 14.0, true)?;
        self.ui
            .number(&mut self.runtime, label, "minWidth", 0.0, true)?;
        self.ui.rgb(&mut self.runtime, label, "color", TEXT)?;
        self.ui.enumeration(
            &mut self.runtime,
            label,
            "whiteSpace",
            "WhiteSpace",
            "Normal",
        )?;
        Ok(label)
    }
    fn button(&mut self, parent: P, text: &str, name: &str, action: usize) -> Result<P> {
        let button = self.create("UnityEngine.UIElements.Button", Some(parent))?;
        self.ui.named(&mut self.runtime, button, name)?;
        self.ui.text(&mut self.runtime, button, text)?;
        self.ui
            .number(&mut self.runtime, button, "fontSize", 14.0, true)?;
        let action = self.runtime.object(action)?;
        self.ui
            .click_handler(&mut self.runtime, button, action, true)?;
        self.ui
            .number(&mut self.runtime, button, "minHeight", 38.0, true)?;
        self.ui
            .number(&mut self.runtime, button, "minWidth", 0.0, true)?;
        self.ui
            .number(&mut self.runtime, button, "flexShrink", 1.0, false)?;
        let width = (text.chars().count() as f32 * 7.4 + 32.0).clamp(104.0, 360.0);
        self.ui
            .number(&mut self.runtime, button, "width", width, true)?;
        self.ui
            .number(&mut self.runtime, button, "marginRight", 8.0, true)?;
        self.ui
            .number(&mut self.runtime, button, "marginBottom", 8.0, true)?;
        self.pad(button, 14.0, 8.0)?;
        self.rounded(button, 6.0)?;
        for property in [
            "borderLeftWidth",
            "borderRightWidth",
            "borderTopWidth",
            "borderBottomWidth",
        ] {
            self.ui
                .number(&mut self.runtime, button, property, 1.0, false)?;
        }
        // Keep the game's border colors unset here: its USS hover/focus rules
        // must be able to provide native interaction feedback.
        self.ui.enumeration(
            &mut self.runtime,
            button,
            "whiteSpace",
            "WhiteSpace",
            "Normal",
        )?;
        self.ui
            .rgb(&mut self.runtime, button, "backgroundColor", RAISED)?;
        self.ui.rgb(&mut self.runtime, button, "color", TEXT)?;
        Ok(button)
    }
    fn command_button(&mut self, parent: P, text: &str, event: usize) -> Result<P> {
        let action = match self.actions.get(&event) {
            Some(action) => *action,
            None => {
                let action = self.ui.action(&mut self.runtime, callback(event)?)?;
                self.actions.insert(event, action);
                action
            }
        };
        self.button(parent, text, &format!("FM27AssistantAction{event}"), action)
    }
    fn heading(&mut self, parent: P, text: &str) -> Result<()> {
        let label = self.label(parent, text)?;
        self.ui
            .number(&mut self.runtime, label, "fontSize", 18.0, true)?;
        self.ui
            .number(&mut self.runtime, label, "marginBottom", 12.0, true)
    }
    fn paragraph(&mut self, parent: P, text: &str) -> Result<()> {
        for chunk in text_chunks(text) {
            let label = self.label(parent, chunk)?;
            self.ui.enumeration(
                &mut self.runtime,
                label,
                "whiteSpace",
                "WhiteSpace",
                "Normal",
            )?;
            self.ui
                .number(&mut self.runtime, label, "marginBottom", 12.0, true)?;
        }
        Ok(())
    }
    fn row(&mut self, parent: P) -> Result<P> {
        let row = self.create(ELEMENT, Some(parent))?;
        self.ui.enumeration(
            &mut self.runtime,
            row,
            "flexDirection",
            "FlexDirection",
            "Row",
        )?;
        self.ui
            .number(&mut self.runtime, row, "minWidth", 0.0, true)?;
        self.ui
            .enumeration(&mut self.runtime, row, "flexWrap", "Wrap", "Wrap")?;
        Ok(row)
    }
    fn input(&mut self, parent: P, name: &str) -> Result<usize> {
        let input = self.create("UnityEngine.UIElements.TextField", Some(parent))?;
        self.ui.named(&mut self.runtime, input, name)?;
        self.ui
            .number(&mut self.runtime, input, "fontSize", 14.0, true)?;
        self.ui
            .number(&mut self.runtime, input, "height", 60.0, true)?;
        self.ui
            .number(&mut self.runtime, input, "minWidth", 0.0, true)?;
        self.ui.rgb(&mut self.runtime, input, "color", TEXT)?;
        self.ui
            .rgb(&mut self.runtime, input, "backgroundColor", SURFACE)?;
        self.rounded(input, 6.0)?;
        self.style_input_children(input)?;
        self.keep(input)
    }
    fn input_text(&mut self, handle: usize) -> Result<String> {
        self.input_text_limit(handle, 2000, 4000)
    }
    fn input_text_limit(
        &mut self,
        handle: usize,
        max_units: usize,
        max_bytes: usize,
    ) -> Result<String> {
        let object = self.runtime.object(handle)?;
        let class = self
            .ui
            .class(&self.runtime, UI_IMAGE, "UnityEngine.UIElements.TextField")?;
        let get = self.ui.method(
            &mut self.runtime,
            class,
            "get_value",
            &[],
            "System.String",
            false,
        )?;
        let value = self.runtime.invoke(get, object, &mut [])?;
        let root = self.runtime.retain(value)?;
        let result = (|| {
            let string = self
                .ui
                .class(&self.runtime, "mscorlib.dll", "System.String")?;
            let get_length = self.ui.method(
                &mut self.runtime,
                string,
                "get_Length",
                &[],
                "System.Int32",
                false,
            )?;
            let value = self.runtime.object(root)?;
            let length = self.runtime.invoke(get_length, value, &mut [])?;
            let length = self
                .runtime
                .value(length)
                .as_u64()
                .filter(|length| *length <= max_units as u64)
                .ok_or_else(|| {
                    "Metin uzunluk sınırını aşıyor. Daha kısa bir metin kullan.".to_owned()
                })? as usize;
            let substring = self.ui.method(
                &mut self.runtime,
                string,
                "Substring",
                &["System.Int32", "System.Int32"],
                "System.String",
                false,
            )?;
            let character = self.ui.method(
                &mut self.runtime,
                string,
                "get_Chars",
                &["System.Int32"],
                "System.Char",
                false,
            )?;
            let mut text = String::new();
            let mut offset = 0usize;
            while offset < length {
                let mut count = (length - offset).min(4096);
                if offset + count < length {
                    let mut last = (offset + count - 1) as i32;
                    let object = self.runtime.object(root)?;
                    let last = self.runtime.invoke(
                        character,
                        object,
                        &mut [(&mut last as *mut i32).cast()],
                    )?;
                    if self
                        .runtime
                        .value(last)
                        .as_u64()
                        .is_some_and(|last| (0xd800..=0xdbff).contains(&last))
                    {
                        count -= 1;
                    }
                }
                let mut start = offset as i32;
                let mut units = count as i32;
                let object = self.runtime.object(root)?;
                let chunk = self.runtime.invoke(
                    substring,
                    object,
                    &mut [
                        (&mut start as *mut i32).cast(),
                        (&mut units as *mut i32).cast(),
                    ],
                )?;
                let chunk = self.runtime.retain(chunk)?;
                let value = self
                    .runtime
                    .object(chunk)
                    .map(|object| self.runtime.value(object));
                let _ = self.runtime.release(chunk);
                let value = value?;
                let decoded = value.as_str().ok_or("Metin tam olarak okunamadı.")?;
                if text.len() + decoded.len() > max_bytes {
                    return Err(format!("Metin en fazla {max_bytes} bayt olabilir."));
                }
                text.push_str(decoded);
                offset += count;
            }
            Ok(text)
        })();
        let _ = self.runtime.release(root);
        result
    }
    fn begin(&mut self, work: impl FnOnce() -> Result<Response> + Send + 'static) -> Result<()> {
        if self.receiver.is_some() {
            return Err("Önce mevcut işlemin tamamlanmasını bekle.".into());
        }
        let (sender, receiver) = mpsc::sync_channel(1);
        std::thread::Builder::new()
            .name("fm27-workspace-request".into())
            .spawn(move || {
                let result = catch_unwind(AssertUnwindSafe(work))
                    .unwrap_or_else(|_| Err("Asistan isteği tamamlanamadı.".into()));
                let _ = sender.send(result);
            })
            .map_err(|_| "Asistan isteği başlatılamadı.")?;
        self.receiver = Some(receiver);
        self.receiver_kind = PendingKind::Read;
        Ok(())
    }
    fn begin_mutation(
        &mut self,
        work: impl FnOnce() -> Result<Response> + Send + 'static,
    ) -> Result<()> {
        self.begin(work)?;
        self.receiver_kind = PendingKind::Mutation;
        Ok(())
    }
    fn advance_ratings_revision(&mut self, revision: u64) {
        if revision <= self.minimum_ratings_revision {
            return;
        }
        self.minimum_ratings_revision = revision;
        self.invalidate_rating_views();
        // A detached page resumes this read after its context is verified;
        // closing the page must not silently lose the pending recomputation.
        self.refresh_projection |= self.roster.is_some();
    }
    fn invalidate_rating_views(&mut self) {
        self.ratings_projection_ready = false;
        self.dashboard = Value::Null;
        self.detail = Value::Null;
        self.clipboard_notice = None;
        self.local.search = Value::Null;
        self.local.comparison = Value::Null;
        self.local.reload = true;
        if let Some(roster) = self.roster.as_mut() {
            for player in &mut roster.players {
                if let Some(row) = player.as_object_mut() {
                    row.remove("role");
                }
            }
        }
        self.ai.poll_receiver = None;
        self.ai.minimum_poll = Instant::now();
        self.ai.last_drawn = Value::Null;
    }
    fn ratings_reply_allowed(&self, data: &Guarded) -> bool {
        data.ratings_revision.is_none_or(|revision| {
            !self.ratings.uncertain && revision >= self.minimum_ratings_revision
        })
    }
    fn undo_available(&self) -> bool {
        self.last_operation.as_ref().is_some_and(|token| {
            token.matches(
                self.selected,
                self.roster
                    .as_ref()
                    .and_then(|r| r.summary["rosterRevision"].as_str()),
            )
        })
    }
    fn discard_projection(&mut self) {
        self.finance.clear_projection();
        self.staff.clear_projection();
        self.ratings.inputs.clear();
        self.local.clear_projection();
        self.tactics.clear_projection();
        self.templates.clear_projection();
        self.reports.clear_projection();
        self.roster = None;
        self.dashboard = Value::Null;
        self.conversation = Value::Null;
        self.ai.poll_receiver = None;
        self.ai.last_drawn = Value::Null;
        self.ai.catalog_status = Value::Null;
        self.ai.last_edit_turn = None;
        self.ai.reviewed_edit_turn = None;
        self.ai.edit_review = Value::Null;
        self.ai.edit_policy = Value::Null;
        self.ai.model_candidate = None;
        self.ai.error = None;
        self.detail = Value::Null;
        self.clipboard_notice = None;
        self.inspection = Value::Null;
        self.journal = Value::Null;
        self.last_receipt = Value::Null;
        self.chat_draft.clear();
        self.chat_input = None;
        self.edit_input = None;
        self.edit_input_key = Value::Null;
        self.edit_draft = None;
        EVENT.store(0, Ordering::Release);
    }
    fn observe_policy(&mut self, policy: Value, observed: Instant) -> Result<()> {
        let incoming_host = policy["hostInstance"].as_str();
        if incoming_host.is_some_and(|host| self.retired_hosts.contains(host)) {
            return Ok(());
        }
        let observation = policy_observation(
            &self.policy_authority,
            self.policy_observed,
            &policy,
            observed,
        );
        if observation == PolicyObservation::Stale {
            if host_changed(&self.policy_authority, &policy) {
                // An unfamiliar host cannot carry old disclosure rights even
                // when its reply is too old to establish a new host epoch.
                self.visibility_barrier = Some(Instant::now());
                self.discard_projection();
                self.policy = Value::Null;
                self.context_verified = false;
                self.refresh_projection = false;
                self.resume_needed = self.page.is_some();
                self.render_screen()?;
            }
            return Ok(());
        }
        if observation == PolicyObservation::NewHost {
            if self.pending_tactic.is_none() {
                self.tactic_notice = None;
                self.tactic_publication = false;
            }
            if let Some(host) = self.policy_authority["hostInstance"].as_str() {
                self.retired_hosts.insert(host.to_owned());
            }
            self.discard_projection();
            self.last_operation = None;
            self.drafts.clear();
            self.draft_policy = Value::Null;
            self.batch = Value::Null;
            self.batch_id = None;
            self.batch_active = false;
            self.batch_labels.clear();
            self.confirmed_capture = None;
            self.ai.pending = None;
            self.ai.model_scope.clear();
            self.ai.last_tactic_turn = None;
            self.local = LocalWorkspace::default();
            self.finance = FinanceWorkspace::default();
            self.staff = StaffWorkspace::default();
            self.tactics = TacticsWorkspace::default();
            self.templates = TemplatesWorkspace::default();
            self.ratings = RatingsWorkspace::default();
            self.reports = ReportsWorkspace {
                reload: true,
                ..Default::default()
            };
            self.minimum_ratings_revision = 0;
            self.ratings_projection_ready = false;
            // Global display preferences carry no disclosure capability. A
            // known write still retains its receiver; only a new-host read may
            // recover its outcome, never a blind write replay.
            self.appearance.settings = Value::Null;
            self.appearance.draft_revision = None;
            self.appearance.minimum_revision = 0;
            self.appearance.host.clear();
            self.appearance.reload = true;
            self.context_verified = false;
            self.refresh_projection = false;
            self.resume_needed = self.page.is_some();
            self.policy = Value::Null;
            self.policy_authority = policy;
            self.policy_observed = observed;
            self.visibility_barrier = Some(Instant::now());
            if self.receiver_kind == PendingKind::Read {
                self.receiver = None;
            }
            self.title("Asistan")?;
            self.message("Asistan bağlantısı yenilendi. Açık kariyer doğrulanıyor…")?;
            self.render_screen()?;
            return Ok(());
        }
        let disclosure_changed = self.policy_authority["editorEnabled"] != policy["editorEnabled"]
            || self.policy_authority["hiddenInformation"] != policy["hiddenInformation"];
        if self.policy_authority != policy {
            self.local.staff = Value::Null;
            self.local.reload = true;
        }
        let changed_scope = self.policy_authority["scope"].as_str().is_some()
            && self.policy_authority["scope"] != policy["scope"];
        if self.policy_authority.is_null() {
            self.policy_observed = observed;
        } else {
            // Host changes still need a reply at least as recent as every
            // successful observation. Same-host authority may advance from an
            // older-started request, without moving this host fence backwards.
            self.policy_observed = self.policy_observed.max(observed);
        }
        if changed_scope {
            if self.pending_tactic.is_none() {
                self.tactic_notice = None;
                self.tactic_publication = false;
            }
            self.reports = ReportsWorkspace {
                reload: true,
                ..Default::default()
            };
            self.local = LocalWorkspace::default();
            self.finance = FinanceWorkspace::default();
            self.staff = StaffWorkspace::default();
            self.tactics = TacticsWorkspace::default();
            self.templates = TemplatesWorkspace::default();
            self.last_operation = None;
            self.selected = None;
            self.offset = 0;
            self.navigation_state.home();
            self.drafts.clear();
            self.draft_policy = Value::Null;
            self.batch = Value::Null;
            self.batch_id = None;
            self.batch_active = false;
            self.batch_labels.clear();
        }
        if policy["hiddenInformation"] != true || policy["editorEnabled"] != true {
            self.staff.clear_projection();
        }
        if policy["hiddenInformation"] != true {
            self.local.revoke_private();
            if disclosure_changed {
                self.preferred_moves_page = 0;
                self.templates.field_offset = 0;
                self.local.revoke_saved_filter_projection();
                self.templates.revoke_private();
            }
            self.drafts
                .retain(|draft| !private_edit(draft.request["field"].as_str().unwrap_or("")));
        }
        if policy["editorEnabled"] != true && self.ai.purpose == AiPurpose::Edits {
            self.ai.purpose = AiPurpose::Chat;
        }
        // Poll again under the new disclosure policy; never retain a
        // previously private batch-result projection across revocation.
        if disclosure_changed {
            self.tactics = TacticsWorkspace::default();
            self.batch = Value::Null;
        }
        // Same-host revisions, rather than request start times, establish
        // successful authority. A separate failure fence controls visibility.
        self.policy_authority = policy.clone();
        if !visibility_can_publish(observed, self.visibility_barrier) {
            return Ok(());
        }
        self.visibility_barrier = None;
        if policy != self.policy {
            let had_projection = self.roster.is_some();
            self.discard_projection();
            if self.receiver_kind == PendingKind::Read {
                self.receiver = None;
            }
            self.policy = policy;
            self.refresh_projection |= had_projection;
            self.render_screen()?;
        }
        Ok(())
    }

    fn workspace_selection(&self) -> WorkspaceSelection {
        WorkspaceSelection {
            player: self.selected,
            field: self.inspection_field.clone(),
        }
    }

    fn finish_edit(&mut self, value: Value, host: String, config: &Config) -> Result<()> {
        self.tactic_notice = None;
        self.tactic_publication = false;
        self.completion_batch_counts = None;
        if value["state"] != "confirmed" {
            self.refresh_required = true;
            return Err(
                "Değişikliğin sonucu doğrulanamadı. Geçmişi kontrol et; tekrar gönderme.".into(),
            );
        }
        self.completion_confirmed = true;
        let field = receipt_field(&value).map(str::to_owned);
        let uid = receipt_uid(&value);
        let same_host = self.policy_authority["hostInstance"].as_str() == Some(&host);
        let same = value["refresh"]["sameWorkspace"].as_bool() == Some(true) && same_host;
        let refreshed = value["refresh"]["state"] == "refreshed";
        let revision = value["refresh"]["rosterRevision"]
            .as_str()
            .filter(|revision| valid_revision(revision))
            .map(str::to_owned);
        let captured_at = value["refresh"]["capturedAt"]
            .as_str()
            .filter(|date| date.len() <= 64 && chrono::DateTime::parse_from_rfc3339(date).is_ok())
            .map(str::to_owned);
        self.discard_projection();
        self.refresh_projection = false;
        self.last_operation = UndoToken::from_receipt(&value);
        self.last_receipt = value;
        self.completion_notice = Some(if refreshed {
            "Değişiklik oyundan geri okunarak doğrulandı. Asistan görünümü hazırlanıyor."
        } else {
            "Değişiklik oyunda doğrulandı; Asistan verileri henüz yenilenemedi. Değişikliği tekrar gönderme."
        }.into());
        self.refresh_required = !refreshed;
        if same {
            self.inspection_field = field;
            if self.selected != uid {
                self.inspection_field = None;
            }
        } else {
            self.navigation_state.home();
            self.offset = 0;
            self.selected = None;
            self.last_operation = None;
            self.inspection_field = None;
        }
        self.render_screen()?;
        if refreshed && same_host {
            if let (Some(captured_at), Some(revision)) = (captured_at, revision) {
                self.confirmed_capture = Some(ConfirmedCapture {
                    summary: json!({"source":"live","capturedAt":captured_at,"rosterRevision":revision}),
                    host: host.clone(),
                });
                let policy = if same {
                    self.policy_authority.clone()
                } else {
                    Value::Null
                };
                let purpose = WorkspacePurpose::Publication {
                    policy,
                    captured_at,
                    revision,
                };
                let selection = self.workspace_selection();
                let path = config.bridge.clone();
                if self.page.is_none() {
                    self.refresh_projection = true;
                    self.stage = "publicationPending".into();
                    return Ok(());
                }
                // The host already performed and committed the full native
                // capture. This only reads that published snapshot, once.
                self.refresh_projection = true;
                return self.begin(move || Ok(workspace_response(&path, purpose, selection)));
            }
        }
        self.refresh_required = true;
        self.stage = "refreshRequired".into();
        self.message("İşlem doğrulandı. Güncel verileri yalnızca okuyarak yenileyebilirsin; işlem tekrar uygulanmaz.")?;
        self.render_screen()
    }

    fn finish_workspace(&mut self, reply: WorkspaceReply) -> Result<()> {
        let is_load = matches!(reply.purpose, WorkspacePurpose::Load);
        if let Some(capture) = reply.capture {
            // Count the definitive native capture once even if OFF or a later
            // projection failure makes its values temporarily inadmissible.
            if is_load {
                self.loads += 1;
                self.navigation_state.home();
                self.offset = 0;
                self.selected = None;
                self.last_operation = None;
                self.inspection_field = None;
            }
            if self.policy_authority["hostInstance"].as_str() == Some(&capture.host)
                && self.page.is_some()
                && !self.resume_needed
                && self.resume_receiver.is_none()
            {
                self.context_verified = true;
            }
            self.confirmed_capture = Some(capture);
        }
        let loaded = match reply.projection {
            Ok(loaded) => loaded,
            Err(error) => {
                if matches!(reply.purpose, WorkspacePurpose::Projection)
                    && !self.ratings_projection_ready
                {
                    self.refresh_projection = false;
                    self.ratings.notice=Some("Analiz ayarları kaydedilmiş olabilir; güncel puan görünümü hazırlanamadı. Analizi yeniden hesapla düğmesi yalnızca Asistan verilerini okur.".into());
                    self.error = Some(error.clone());
                    self.message(&error)?;
                    return self.render_screen();
                }
                self.discard_projection();
                self.refresh_required = true;
                // One safe reprojection may recover a confirmed Load whose
                // policy changed; a failed projection is never a write retry.
                self.refresh_projection = is_load && self.confirmed_capture.is_some();
                self.stage = "refreshRequired".into();
                self.error = Some(error.clone());
                self.message(&error)?;
                return self.render_screen();
            }
        };
        let preserve = reply.purpose.preserves(&loaded.policy);
        let receipt_operation = self.last_receipt["operationId"].as_str().map(str::to_owned);
        let receipt_refresh = self.last_receipt["refresh"].clone();
        self.observe_policy(loaded.policy.clone(), loaded.observed)?;
        if !response_allowed(&loaded.policy, &self.policy) {
            self.refresh_projection = true;
            self.stage = "reprojecting".into();
            return self.render_screen();
        }
        if self.ratings.uncertain || loaded.ratings_revision < self.minimum_ratings_revision {
            self.refresh_projection = !self.ratings.uncertain;
            return self.render_screen();
        }
        self.advance_ratings_revision(loaded.ratings_revision);
        if self.confirmed_capture.as_ref().is_some_and(|capture| {
            self.policy_authority["hostInstance"].as_str() == Some(&capture.host)
                && capture.summary["capturedAt"] == loaded.roster.summary["capturedAt"]
                && (capture.summary["club"].is_null()
                    || capture.summary["club"] == loaded.roster.summary["club"])
                && (capture.summary["rosterRevision"].is_null()
                    || capture.summary["rosterRevision"] == loaded.roster.summary["rosterRevision"])
        }) && self.page.is_some()
            && !self.resume_needed
            && self.resume_receiver.is_none()
        {
            self.context_verified = true;
        }
        if !preserve {
            self.navigation_state.home();
            self.offset = 0;
            self.selected = None;
            self.last_operation = None;
            self.inspection_field = None;
        }
        let selected_exists = self.selected.is_some_and(|uid| {
            loaded
                .roster
                .players
                .iter()
                .any(|player| player["id"].as_u64() == Some(uid))
        });
        self.local.compare_ids.retain(|id| {
            loaded
                .roster
                .players
                .iter()
                .any(|p| p["id"].as_u64() == Some(*id))
        });
        self.navigation_state.retain_player_context(selected_exists);
        if !selected_exists {
            self.selected = None;
        }
        self.offset = self
            .offset
            .min(loaded.roster.players.len().saturating_sub(1) / 25 * 25);
        self.dashboard = loaded.dashboard;
        self.detail = if selected_exists {
            loaded.detail
        } else {
            Value::Null
        };
        self.inspection = if selected_exists {
            loaded.inspection
        } else {
            Value::Null
        };
        self.journal = if selected_exists {
            loaded.journal
        } else {
            Value::Null
        };
        if let Some(operation) = receipt_operation {
            if let Some(row) = self
                .journal
                .as_array()
                .into_iter()
                .flatten()
                .find(|row| row["operationId"].as_str() == Some(&operation))
            {
                // Reuse only the newly policy-projected journal row. The old
                // acknowledgement never patches a fresh roster scalar.
                self.last_receipt = row.clone();
                self.last_receipt["refresh"] = receipt_refresh;
            }
        }
        self.ai.poll_receiver = None;
        self.ai.minimum_poll = Instant::now();
        self.conversation = loaded.conversation;
        if !preserve
            || self.roster.as_ref().is_none_or(|roster| {
                roster.summary["rosterRevision"] != loaded.roster.summary["rosterRevision"]
            })
        {
            self.finance.clear_projection();
        }
        self.roster = Some(loaded.roster);
        self.ratings_projection_ready = true;
        if self.tactic_publication {
            self.tactics.reload = false;
            self.tactics.journal_reload = true;
            self.tactic_publication = false;
        }
        self.refresh_projection = false;
        self.refresh_required = false;
        if self.completion_notice.is_some() && self.completion_confirmed {
            self.completion_notice = Some(
                if let Some((confirmed, total)) = self.completion_batch_counts {
                    format!(
                        "Toplu işlem sonuçları: {confirmed}/{total} değişiklik doğrulandı. Asistanın güncel görünümü hazır."
                    )
                } else {
                    "Değişiklik oyunda doğrulandı. Asistan verileri güncellendi; kalıcı kayıt için FM’den kaydet.".into()
                },
            );
        }
        self.staff.publication = false;
        self.stage = "loaded".into();
        self.error = loaded.view_error;
        if self.last_operation.as_ref().is_some_and(|token| {
            !token.matches(
                self.selected,
                self.roster
                    .as_ref()
                    .and_then(|r| r.summary["rosterRevision"].as_str()),
            )
        }) {
            self.last_operation = None;
        }
        if let Some(rows) = self.journal.as_array() {
            if self.last_operation.is_none() {
                self.last_operation =
                    rows.iter()
                        .filter_map(UndoToken::from_receipt)
                        .find(|token| {
                            token.matches(
                                self.selected,
                                self.roster
                                    .as_ref()
                                    .and_then(|r| r.summary["rosterRevision"].as_str()),
                            )
                        });
            }
        }
        if self.context_verified {
            let summary = self
                .roster
                .as_ref()
                .ok_or("Kadro görünümü hazır değil.")?
                .summary
                .clone();
            self.title(summary["club"].as_str().unwrap_or("Asistan"))?;
            self.message(if self.error.is_some() { "Kadro güncellendi. Bazı ayrıntılar yeniden okunmalı; eski değerler gösterilmiyor." }
                else if self.completion_notice.is_some() { "İşlem doğrulandı; kadro, profil, analiz ve asistan görünümü güncellendi. Kalıcı kayıt için FM’den kaydet." }
                else { "Güncel kadro ve asistan görünümü hazır." })?;
        }
        self.render_screen()
    }
    fn current_edit_params(&mut self) -> Result<Value> {
        if self.pending_tactic.is_some() || self.pending_staff.is_some() {
            return Err(
                "Önce taktik işleminin durumunu doğrula; yeni değişiklik gönderilmedi.".into(),
            );
        }
        if self.batch_active {
            return Err("Toplu işlem devam ediyor; yeni düzenleme eklenemez.".into());
        }
        if self.policy["editorEnabled"] != true || !self.context_verified || self.refresh_required {
            return Err("Düzenleme için güncel kadro ve açık Editör gerekli.".into());
        }
        let raw = self.input_text(self.edit_input.ok_or("Önce düzenlenecek alanı seç.")?)?;
        let field = self.inspection["field"]
            .as_str()
            .ok_or("Önce alanı yeniden oku.")?;
        if private_edit(field) && self.policy["hiddenInformation"] != true {
            return Err("Bu alan için Gizli bilgiler açık olmalı.".into());
        }
        let unit = self.inspection["unit"]
            .as_str()
            .ok_or("Alan birimi okunamadı.")?;
        let after = parse_edit_input(unit, &raw)?;
        if self.inspection["canEdit"] != true {
            return Err("Bu alan şu anda düzenlenemiyor.".into());
        }
        if unit == "positionProficiency"
            && !after
                .as_u64()
                .is_some_and(|value| (1..=20).contains(&value))
        {
            return Err("Yeni pozisyon yatkınlığı 1–20 olmalı; 0 değeri yazılamaz.".into());
        }
        if unit == "reputation"
            && !after
                .as_u64()
                .is_some_and(|value| (1..=10000).contains(&value))
        {
            return Err("Yeni ham itibar 1–10000 olmalı; 0 değeri yazılamaz.".into());
        }
        validate_special_target(unit, &after)?;
        validate_contract_target(field, &after, Some(&self.inspection))?;
        let params = json!({"action":"apply","request":{"field":field,"context":self.inspection["context"],
            "expectedBefore":{"unit":unit,"value":self.inspection["value"]},"requestedAfter":{"unit":unit,"value":after}}});
        crate::panel_edits::request(params)
    }
    fn begin_batch_call(
        &mut self,
        config: &Config,
        method: &'static str,
        params: Value,
        mutation: bool,
    ) -> Result<()> {
        if mutation && (self.pending_tactic.is_some() || self.pending_staff.is_some()) {
            return Err(
                "Önce devam eden işlemin durumunu doğrula; toplu işlem başlatılmadı.".into(),
            );
        }
        let path = config.bridge.clone();
        self.begin(move || {
            let (value, host) = crate::overlay::bridge_bound(&path, method, params)?;
            Ok(Response::Batch { value, host })
        })?;
        if mutation {
            self.receiver_kind = PendingKind::Mutation;
        }
        self.batch_polled = Instant::now();
        Ok(())
    }
    fn finish_batch(&mut self, value: Value, host: String, config: &Config) -> Result<()> {
        if value["batchId"].as_str() != self.batch_id.as_deref()
            || self.policy_authority["hostInstance"].as_str() != Some(&host)
            || !matches!(
                value["state"].as_str(),
                Some(
                    "absent"
                        | "queued"
                        | "running"
                        | "completed"
                        | "partial"
                        | "cancelled"
                        | "interrupted"
                )
            )
        {
            return Err(
                "Toplu işlem yanıtı bu oturumla eşleşmiyor. Yazma isteğini tekrar gönderme.".into(),
            );
        }
        if value["state"] == "absent" {
            if value["sealed"] != true
                || value["total"] != 0
                || value["confirmed"] != 0
                || value["finished"] != 0
                || value["items"]
                    .as_array()
                    .is_none_or(|items| !items.is_empty())
            {
                return Err(
                    "Toplu istek yokluğu doğrulanamadı; başlangıç isteğini tekrar gönderme.".into(),
                );
            }
            // The host durably seals an absent ID against every delayed Start.
            self.batch_active = false;
            self.batch_failures = 0;
            self.batch = value;
            self.completion_confirmed = false;
            self.completion_batch_counts = None;
            self.completion_notice = Some("Toplu istek kayda alınmamış. Alanları yeniden okuyup yeni taslak hazırlayabilirsin; önceki başlangıç isteği tekrar gönderilmez.".into());
            self.refresh_required = self.batch["requiresRefresh"] == true;
            if self.batch["observation"]["state"] == "ready" {
                if let Some(revision) = self.batch["observation"]["captureRevision"]
                    .as_str()
                    .filter(|revision| valid_revision(revision))
                {
                    let purpose = WorkspacePurpose::Committed {
                        policy: self.batch_policy.clone(),
                        revision: revision.into(),
                    };
                    let selection = self.workspace_selection();
                    let path = config.bridge.clone();
                    self.refresh_projection = true;
                    self.render_screen()?;
                    if self.page.is_some() {
                        return self
                            .begin(move || Ok(workspace_response(&path, purpose, selection)));
                    }
                }
            }
            return self.render_screen();
        }
        let total = value["total"]
            .as_u64()
            .filter(|total| (1..=16).contains(total))
            .ok_or("Toplu işlem sayısı geçersiz.")?;
        let items = value["items"]
            .as_array()
            .filter(|items| items.len() == total as usize)
            .ok_or("Toplu işlem adımları eksik.")?;
        let mut indices = HashSet::new();
        for item in items {
            let index = item["index"]
                .as_u64()
                .filter(|index| *index < total)
                .ok_or("Toplu işlem sırası geçersiz.")?;
            if !indices.insert(index)
                || !matches!(
                    item["state"].as_str(),
                    Some(
                        "queued"
                            | "running"
                            | "confirmed"
                            | "rejected"
                            | "indeterminate"
                            | "skipped"
                            | "cancelled"
                            | "interrupted"
                    )
                )
            {
                return Err("Toplu işlem adımının durumu geçersiz.".into());
            }
        }
        let active = batch_is_active(&value);
        let finished = value["finished"]
            .as_u64()
            .filter(|finished| *finished <= total)
            .ok_or("Toplu işlem ilerlemesi geçersiz.")?;
        let confirmed = value["confirmed"]
            .as_u64()
            .filter(|confirmed| *confirmed <= finished)
            .ok_or("Toplu işlem onay sayısı geçersiz.")?;
        let just_finished = self.batch_active && !active;
        self.batch_active = active;
        self.batch_failures = 0;
        self.batch = value;
        if self.batch["requiresRefresh"] == true {
            self.discard_projection();
            self.refresh_projection = false;
            self.refresh_required = true;
        }
        if just_finished {
            self.completion_batch_counts = Some((confirmed, total));
            self.completion_confirmed = confirmed > 0;
            self.completion_notice = Some(format!(
                "Toplu işlem tamamlandı: {confirmed}/{total} değişiklik oyundan doğrulandı. Her adımın sonucu aşağıda ayrı gösterilir."
            ));
            if self.batch["observation"]["state"] == "ready" {
                if let Some(revision) = self.batch["observation"]["captureRevision"]
                    .as_str()
                    .filter(|revision| valid_revision(revision))
                {
                    let purpose = WorkspacePurpose::Committed {
                        policy: self.batch_policy.clone(),
                        revision: revision.into(),
                    };
                    let selection = self.workspace_selection();
                    let path = config.bridge.clone();
                    self.refresh_projection = true;
                    if self.page.is_none() {
                        return Ok(());
                    }
                    self.render_screen()?;
                    return self.begin(move || Ok(workspace_response(&path, purpose, selection)));
                }
            }
        }
        self.render_screen()
    }
    fn inspect_field(&mut self, field: &'static str, config: &Config) -> Result<()> {
        if self.policy["editorEnabled"] != true || !self.context_verified || self.refresh_required {
            return Err("Düzenleme için güncel kadro ve açık Editör gerekli.".into());
        }
        if private_edit(field) && self.policy["hiddenInformation"] != true {
            return Err("Bu alan için Gizli bilgiler açık olmalı.".into());
        }
        let roster = self.roster.as_ref().ok_or("Önce güncel kadroyu yükle.")?;
        let uid = self
            .selected
            .filter(|uid| {
                roster
                    .players
                    .iter()
                    .any(|player| player["id"].as_u64() == Some(*uid))
            })
            .or_else(|| roster.players.first()?["id"].as_u64())
            .ok_or("Önce bir oyuncu seç.")?;
        self.selected = Some(uid);
        self.inspection_field = Some(field.into());
        self.attribute_picker = false;
        self.position_picker = false;
        self.reputation_picker = false;
        self.navigation_state.go(Screen::Editor);
        self.inspection = Value::Null;
        self.edit_input = None;
        self.edit_draft = None;
        let path = config.bridge.clone();
        self.begin(move || {
            Ok(Response::Inspection(guarded_read(
                &path,
                "gameEdits",
                json!({"action":"inspect","field":field,"playerId":uid}),
            )?))
        })
    }
    fn copy_selected_player(&mut self, kind: CopyPlayerValue) -> Result<()> {
        self.clipboard_notice = None;
        if self.navigation_state.current != Screen::Player
            || self.resume_needed
            || self.resume_receiver.is_some()
        {
            return Err("Önce güncel oyuncu profilini aç.".into());
        }
        let revision = self.local_revision()?;
        let (uid, text) = player_copy_text(
            self.roster.as_ref().ok_or("Önce kadroyu yükle.")?,
            &self.detail,
            self.selected,
            kind,
        )?;
        let copied = self.copy_text_through_unity(&text).unwrap_or(false);
        let message = if copied {
            match kind {
                CopyPlayerValue::Name => "Oyuncunun adı panoya kopyalandı.",
                CopyPlayerValue::Id => "Oyuncunun kimliği panoya kopyalandı.",
            }
        } else {
            "Panoya kopyalama şu anda doğrulanamadı. Oyuncu bilgisi profil ekranında görülebilir."
        };
        self.clipboard_notice = Some((uid, revision, message.into()));
        Ok(())
    }
    /// Exact shipped GUIUtility methods129266/129267, metadata tokens148/149.
    /// The clipboard is touched only for an explicit fixed player-copy action.
    fn copy_text_through_unity(&mut self, text: &str) -> Result<bool> {
        let class = self.ui.class(
            &self.runtime,
            "UnityEngine.IMGUIModule.dll",
            "UnityEngine.GUIUtility",
        )?;
        let set = self.ui.method(
            &mut self.runtime,
            class,
            "set_systemCopyBuffer",
            &["System.String"],
            "System.Void",
            true,
        )?;
        let get = self.ui.method(
            &mut self.runtime,
            class,
            "get_systemCopyBuffer",
            &[],
            "System.String",
            true,
        )?;
        let string = self
            .ui
            .class(&self.runtime, "mscorlib.dll", "System.String")?;
        let equals = self.ui.method(
            &mut self.runtime,
            string,
            "op_Equality",
            &["System.String", "System.String"],
            "System.Boolean",
            true,
        )?;
        let expected = self.runtime.new_string(text)?;
        let expected = self.runtime.retain(expected)?;
        let result: Result<bool> = (|| {
            let argument = self.runtime.object(expected)?;
            self.runtime.invoke(set, ptr::null_mut(), &mut [argument])?;
            let actual = self.runtime.invoke(get, ptr::null_mut(), &mut [])?;
            if actual.is_null() {
                return Ok(false);
            }
            let actual = self.runtime.retain(actual)?;
            let compared: Result<bool> = (|| {
                let left = self.runtime.object(expected)?;
                let right = self.runtime.object(actual)?;
                let equal = self
                    .runtime
                    .invoke(equals, ptr::null_mut(), &mut [left, right])?;
                Ok(self.runtime.value(equal).as_bool() == Some(true))
            })();
            let released = self.runtime.release(actual);
            let equal = compared?;
            released?;
            Ok(equal)
        })();
        let released = self.runtime.release(expected);
        let equal = result?;
        released?;
        Ok(equal)
    }
    fn send_ai(&mut self, config: &Config) -> Result<()> {
        if self.ai.action_receiver.is_some()
            || self.ai.pending.is_some()
            || self.conversation["busy"] == true
        {
            return Err("Önce gönderilen mesajın veya etkin yanıtın sonucunu bekle.".into());
        }
        self.local_revision()?;
        let scope = self.conversation["scope"]
            .as_str()
            .filter(|scope| !scope.is_empty())
            .ok_or("Önce sohbet durumunu güncelle.")?
            .to_owned();
        let host = self.policy["hostInstance"]
            .as_str()
            .ok_or("Asistan bağlantısı doğrulanamadı.")?
            .to_owned();
        let prompt = self.input_text(self.chat_input.ok_or("Mesaj alanı hazır değil.")?)?;
        if prompt.trim().is_empty() {
            return Err("Önce mesajını yaz.".into());
        }
        let mut random = [0u8; 16];
        getrandom::fill(&mut random).map_err(|_| "Mesaj kimliği hazırlanamadı.")?;
        let id: String = random.iter().map(|byte| format!("{byte:02x}")).collect();
        let purpose = self.ai.purpose;
        if purpose == AiPurpose::Edits && self.policy["editorEnabled"] != true {
            return Err("Editör taslağı istemek için Editör açık olmalı.".into());
        }
        let mut params = json!({"requestId":id,"scope":scope,"prompt":prompt});
        if purpose != AiPurpose::Chat {
            params["rosterRevision"] = json!(self.local_revision()?);
        }
        self.begin_ai_action(
            config,
            match purpose {
                AiPurpose::Chat => AiAction::Send,
                AiPurpose::Tactics => AiAction::TacticSend,
                AiPurpose::Edits => AiAction::EditSend,
            },
            match purpose {
                AiPurpose::Chat => "sendOnce",
                AiPurpose::Tactics => "sendTacticFileOnce",
                AiPurpose::Edits => "sendEditOnce",
            },
            params,
        )?;
        self.ai.pending = Some(PendingAi {
            id,
            scope,
            host,
            turn: None,
            purpose,
        });
        self.chat_draft.clear();
        if let Some(input) = self.chat_input {
            self.set_input(input, "")?;
        }
        self.ai.messages_offset = 0;
        self.ai.follow = true;
        self.ai.failures = 0;
        self.ai.error = None;
        self.refresh_chat_widgets()
    }
    fn accept_ai_admission(&mut self, value: Value, host: String) -> Result<()> {
        let Some(pending) = self.ai.pending.as_mut() else {
            return Ok(());
        };
        if value["requestId"] != pending.id {
            return Ok(());
        }
        if host != pending.host || value["sealed"] != true {
            return Err("Mesaj kabul durumu bu isteğe ait değil.".into());
        }
        match value["state"].as_str() {
            Some("admitted") => {
                let turn = value["turnId"]
                    .as_i64()
                    .filter(|id| *id > 0)
                    .ok_or("Mesajın gerçek yanıt kimliği doğrulanamadı.")?;
                if pending.turn.is_some_and(|id| id != turn) {
                    return Err("Mesaj yanıt kimliği değişti.".into());
                }
                pending.turn = Some(turn);
            }
            Some("absent" | "retired") => {
                let retired = value["state"] == "retired";
                self.ai.pending = None;
                self.ai.error = None;
                self.message(if retired {"Önceki mesaj bu sohbet bağlamında etkin değil. Yeni mesaj yazabilirsin."}else{"Mesaj gönderilmediği doğrulandı. Yeni mesaj yazabilirsin; önceki istek tekrarlanmayacak."})?;
            }
            _ => return Err("Mesaj kabul durumu desteklenmiyor.".into()),
        }
        Ok(())
    }
    fn reconcile_ai_turn(&mut self) {
        let done = self.ai.pending.as_ref().is_some_and(|pending| {
            pending.host == self.policy["hostInstance"].as_str().unwrap_or("")
                && self.conversation["scope"] == pending.scope
                && pending.turn.is_some_and(|turn| {
                    self.conversation["messages"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .any(|message| {
                            message["id"].as_i64() == Some(turn)
                                && message["role"] == "assistant"
                                && matches!(
                                    message["state"].as_str(),
                                    Some("complete" | "failed" | "interrupted")
                                )
                        })
                })
        });
        if done {
            self.ai.pending = None;
            self.ai.error = None;
        }
        if self.conversation["busy"] != true {
            self.ai.cancel_requested = None;
        }
    }
    fn update_ai(&mut self, config: &Config) -> Result<()> {
        if let Some(result) = take_result(&mut self.ai.cancel_receiver) {
            self.ai.minimum_poll = Instant::now();
            match result {
                Ok(data) => {
                    // This acknowledgement may predate a later turn/model.
                    // Its captured transcript never replaces current state.
                    if response_allowed(&data.policy, &self.policy) {
                        if self.page.is_some() && self.context_verified {
                            self.begin_ai_poll(config)?;
                        }
                    } else {
                        self.observe_policy(data.policy, data.observed)?;
                    }
                }
                Err(error) => {
                    self.ai.error = Some(error);
                    self.ai.cancel_requested = None;
                }
            }
            self.refresh_chat_widgets()?;
        }
        if let Some(result) = take_result(&mut self.ai.action_receiver) {
            let kind = self.ai.action.take();
            self.ai.minimum_poll = Instant::now();
            match result {
                Ok(data) => match kind {
                    Some(AiAction::Catalog) => {
                        if response_allowed(&data.policy, &self.policy)
                            && self.ratings_reply_allowed(&data)
                            && self.context_verified
                            && !self.refresh_required
                        {
                            self.ai.catalog_status = data.value;
                            self.ai.error = None;
                            self.ai.failures = 0;
                            if self.page.is_some() {
                                self.begin_ai_poll(config)?;
                            }
                        } else {
                            self.observe_policy(data.policy, data.observed)?;
                        }
                    }
                    Some(AiAction::Send | AiAction::TacticSend | AiAction::EditSend) => {
                        let expected = self.ai.pending.as_ref().is_some_and(|pending| {
                            data.value["requestId"] == pending.id
                                && data.value["scope"] == pending.scope
                                && data.policy["hostInstance"] == pending.host
                        });
                        if expected && response_allowed(&data.policy, &self.policy) {
                            self.ai.error = None;
                            // A long original response can predate a Stop or
                            // streamed read. Its ID acknowledgement never
                            // replaces current transcript state; query fresh.
                            if self.page.is_some() {
                                self.begin_ai_poll(config)?;
                            }
                        } else {
                            self.observe_policy(data.policy, data.observed)?;
                        }
                        // A sealed absent/retired ID cannot be revived by a late action reply.
                    }
                    Some(AiAction::Model) => {
                        self.ai.error = None;
                        // Model-setting acknowledgement can predate a later
                        // preference change or streamed state; always re-read.
                        if response_allowed(&data.policy, &self.policy) {
                            if self.page.is_some() && self.context_verified {
                                self.begin_ai_poll(config)?;
                            }
                        } else {
                            self.observe_policy(data.policy, data.observed)?;
                        }
                    }
                    None => {}
                },
                Err(error) => {
                    self.message(&error)?;
                    self.ai.error = Some(error);
                    self.ai.failures = 0;
                }
            }
            self.refresh_chat_widgets()?;
        }
        if let Some(result) = take_result(&mut self.ai.poll_receiver) {
            match result {
                Ok(reply) => {
                    let mut failed = false;
                    if let Some(admission) = reply.admission {
                        match admission {
                            Ok((value, host)) => {
                                if let Err(error) = self.accept_ai_admission(value, host) {
                                    failed = true;
                                    self.ai.error = Some(error);
                                }
                            }
                            Err(error) => {
                                failed = true;
                                self.ai.error = Some(error);
                            }
                        }
                    }
                    match reply.state {
                        Ok(data) if data.observed >= self.ai.minimum_poll => {
                            self.accept_ai_state(data)?;
                            self.reconcile_ai_turn();
                        }
                        Ok(_) => {}
                        Err(error) => {
                            failed = true;
                            self.ai.error = Some(error);
                            self.conversation = Value::Null;
                        }
                    }
                    if failed {
                        self.ai.failures = self.ai.failures.saturating_add(1);
                    } else {
                        self.ai.failures = 0;
                        self.ai.error = None;
                    }
                }
                Err(error) => {
                    self.ai.failures = self.ai.failures.saturating_add(1);
                    self.ai.error = Some(error);
                    self.conversation = Value::Null;
                }
            }
            self.refresh_chat_widgets()?;
        }
        if self.page.is_some()
            && self.context_verified
            && self.ai.failures < 5
            && self.ai.poll_receiver.is_none()
            && self.ai.polled.elapsed() >= Duration::from_millis(750)
            && (self.navigation_state.current == Screen::Chat || self.conversation["busy"] == true)
        {
            self.begin_ai_poll(config)?;
        }
        Ok(())
    }
    fn ai_read_state(path: &Path, revision: &str) -> Result<Guarded> {
        let data = guarded_read(path, "state", Value::Null)?;
        let observation = crate::overlay::bridge(path, "observationStatus", json!({}))?;
        if !observation_ready(&observation, &json!(revision))
            || workspace_policy(path)? != data.policy
        {
            return Err(
                "Kadro veya bilgi tercihleri değişti. Sohbet güncel çalışma alanını bekliyor."
                    .into(),
            );
        }
        Ok(data)
    }
    fn begin_ai_poll(&mut self, config: &Config) -> Result<()> {
        if self.ai.poll_receiver.is_some() {
            return Ok(());
        }
        let revision = self
            .roster
            .as_ref()
            .and_then(|r| r.summary["rosterRevision"].as_str())
            .map(str::to_owned);
        // Status can seal absence; never race it with the original Send.
        let pending = (!matches!(
            self.ai.action,
            Some(AiAction::Send | AiAction::TacticSend | AiAction::EditSend)
        ))
        .then(|| self.ai.pending.as_ref().map(|pending| pending.id.clone()))
        .flatten();
        let path = config.bridge.clone();
        let (sender, receiver) = mpsc::sync_channel(1);
        std::thread::Builder::new()
            .name("fm27-ai-state".into())
            .spawn(move || {
                let result = catch_unwind(AssertUnwindSafe(|| {
                    let admission = pending.map(|id| {
                        crate::overlay::bridge_bound(&path, "sendStatus", json!({"requestId":id}))
                    });
                    let state = revision
                        .as_deref()
                        .ok_or_else(|| "Güncel kadro görünümü bekleniyor.".to_owned())
                        .and_then(|revision| Self::ai_read_state(&path, revision));
                    Ok(AiPoll { state, admission })
                }))
                .unwrap_or_else(|_| Err("Asistan durumu okunamadı.".into()));
                let _ = sender.send(result);
            })
            .map_err(|_| "Asistan durum okuması başlatılamadı.")?;
        self.ai.poll_receiver = Some(receiver);
        self.ai.polled = Instant::now();
        Ok(())
    }
    fn begin_ai_action(
        &mut self,
        config: &Config,
        kind: AiAction,
        method: &'static str,
        params: Value,
    ) -> Result<()> {
        if self.ai.action_receiver.is_some() {
            return Err("Önce gönderilen asistan isteğinin sonucunu bekle.".into());
        }
        let revision = self.local_revision()?;
        let path = config.bridge.clone();
        let (sender, receiver) = mpsc::sync_channel(1);
        std::thread::Builder::new()
            .name("fm27-ai-action".into())
            .spawn(move || {
                let result = catch_unwind(AssertUnwindSafe(|| {
                    let value = guarded_read(&path, method, params)?;
                    if !matches!(kind,AiAction::Catalog) {
                        let observation=crate::overlay::bridge(&path,"observationStatus",json!({}))?;
                        if !observation_ready(&observation,&json!(revision)) || workspace_policy(&path)?!=value.policy {
                            return Err("İstekten sonra kadro veya bilgi tercihleri değişti. Güncel durum yalnız okunacak.".into());
                        }
                    }
                    Ok(value)
                }))
                .unwrap_or_else(|_| Err("Asistan isteğinin sonucu alınamadı.".into()));
                let _ = sender.send(result);
            })
            .map_err(|_| "Asistan isteği başlatılamadı.")?;
        self.ai.action_receiver = Some(receiver);
        self.ai.minimum_poll = Instant::now();
        self.ai.action = Some(kind);
        self.ai.error = None;
        Ok(())
    }
    fn ai_conversation_allowed(&self, data: &Guarded) -> bool {
        let value = &data.value;
        response_allowed(&data.policy, &self.policy)
            && self.context_verified
            && !self.refresh_required
            && self.roster.as_ref().is_some_and(|r| {
                value["source"] == "live"
                    && value["capturedAt"] == r.summary["capturedAt"]
                    && value["club"] == r.summary["club"]
            })
            && value["scope"]
                .as_str()
                .is_some_and(|scope| !scope.is_empty() && scope.len() <= 512)
            && value["busy"].as_bool().is_some()
            && (value["busy"] == true) == value["activeTurnId"].as_i64().is_some_and(|id| id > 0)
            && value["messages"]
                .as_array()
                .is_some_and(|messages| messages.len() <= 40)
    }
    fn accept_ai_state(&mut self, data: Guarded) -> Result<()> {
        if !self.ai_conversation_allowed(&data) {
            self.conversation = Value::Null;
            self.observe_policy(data.policy, data.observed)?;
            return self.refresh_chat_widgets();
        }
        if self.ai.model_scope != data.value["scope"].as_str().unwrap_or("") {
            self.ai.model_scope = data.value["scope"].as_str().unwrap_or("").to_owned();
            self.ai.model_candidate = data.value["model"].as_str().map(str::to_owned);
            self.ai.messages_offset = 0;
            self.ai.last_drawn = Value::Null;
        }
        self.conversation = data.value;
        if let Some(message) = self.conversation["messages"]
            .as_array()
            .into_iter()
            .flatten()
            .rev()
            .find(|message| {
                message["role"] == "assistant"
                    && message["purpose"] == "tactics"
                    && message["state"] == "complete"
                    && message["draftAvailable"] == true
                    && message["id"].as_i64().is_some_and(|id| id > 0)
            })
        {
            self.ai.last_tactic_turn = Some(AiDraftTurn {
                id: message["id"]
                    .as_i64()
                    .ok_or("Taktik yanıt kimliği eksik.")?,
                scope: self.conversation["scope"].as_str().unwrap_or("").into(),
                host: self.policy["hostInstance"].as_str().unwrap_or("").into(),
            });
        } else {
            self.ai.last_tactic_turn = None;
        }
        self.ai.last_edit_turn = self.last_ai_draft_turn("edits");
        self.reconcile_ai_turn();
        self.refresh_chat_widgets()
    }
    fn ai_tactic_review_ready(&self) -> bool {
        self.ai_draft_turn_ready(self.ai.last_tactic_turn.as_ref(), "tactics")
    }
    fn last_ai_draft_turn(&self, purpose: &str) -> Option<AiDraftTurn> {
        let message = self.conversation["messages"]
            .as_array()?
            .iter()
            .rev()
            .find(|message| {
                message["role"] == "assistant"
                    && message["purpose"] == purpose
                    && message["state"] == "complete"
                    && message["draftAvailable"] == true
                    && message["id"].as_i64().is_some_and(|id| id > 0)
            })?;
        Some(AiDraftTurn {
            id: message["id"].as_i64()?,
            scope: self.conversation["scope"].as_str()?.into(),
            host: self.policy["hostInstance"].as_str()?.into(),
        })
    }
    fn ai_draft_turn_ready(&self, turn: Option<&AiDraftTurn>, purpose: &str) -> bool {
        turn.is_some_and(|turn| {
            turn.scope == self.conversation["scope"].as_str().unwrap_or("")
                && turn.host == self.policy["hostInstance"].as_str().unwrap_or("")
                && self.conversation["messages"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .any(|message| {
                        message["id"].as_i64() == Some(turn.id)
                            && message["role"] == "assistant"
                            && message["state"] == "complete"
                            && message["purpose"] == purpose
                            && message["draftAvailable"] == true
                    })
        })
    }
    fn ai_edit_review_ready(&self) -> bool {
        self.policy["editorEnabled"] == true
            && self.ai_draft_turn_ready(self.ai.last_edit_turn.as_ref(), "edits")
    }
    fn ai_edit_review_current(&self) -> bool {
        self.policy["editorEnabled"] == true
            && self.context_verified
            && !self.refresh_required
            && self.ai.edit_policy == self.policy
            && self.ai_draft_turn_ready(self.ai.reviewed_edit_turn.as_ref(), "edits")
            && self.roster.as_ref().is_some_and(|roster| {
                self.ai.edit_review["plan"]["rosterRevision"] == roster.summary["rosterRevision"]
            })
            && self.ai.edit_review["plan"]["policyRevision"] == self.policy["revision"]
    }
    fn review_ai_edit(&mut self, config: &Config) -> Result<()> {
        if !self.ai_edit_review_ready() {
            return Err(
                "İncelenecek tamamlanmış bir editör taslağı bulunmuyor veya Editör kapalı.".into(),
            );
        }
        let revision = self.local_revision()?;
        let turn = self
            .ai
            .last_edit_turn
            .as_ref()
            .ok_or("Editör yanıtı bulunmuyor.")?;
        let (id, scope, host) = (turn.id, turn.scope.clone(), turn.host.clone());
        let path = config.bridge.clone();
        self.begin(move || {
            let data = guarded_read(
                &path,
                "reviewEditTurn",
                json!({"rosterRevision":revision,"turnId":id}),
            )?;
            let observation = crate::overlay::bridge(&path, "observationStatus", json!({}))?;
            if workspace_policy(&path)? != data.policy
                || !observation_ready(&observation, &json!(revision))
                || data.policy["editorEnabled"] != true
            {
                return Err(
                    "AI editör incelemesi sırasında kadro veya bilgi tercihleri değişti.".into(),
                );
            }
            validate_ai_edit_review(&data.value, &revision, &data.policy)?;
            Ok(Response::AiEditReview {
                data,
                revision,
                turn: id,
                scope,
                host,
            })
        })
    }
    fn review_ai_tactic(&mut self, config: &Config) -> Result<()> {
        if !self.ai_tactic_review_ready() {
            return Err("İncelenecek tamamlanmış ve doğrulanmış taktik yanıtı bulunmuyor.".into());
        }
        let revision = self.local_revision()?;
        let turn = self
            .ai
            .last_tactic_turn
            .as_ref()
            .ok_or("Taktik yanıtı bulunmuyor.")?;
        let id = turn.id;
        let scope = turn.scope.clone();
        let host = turn.host.clone();
        let path = config.bridge.clone();
        self.begin(move || {
            let data = guarded_read(
                &path,
                "reviewTacticFileTurn",
                json!({"rosterRevision":revision,"turnId":id}),
            )?;
            let observation = crate::overlay::bridge(&path, "observationStatus", json!({}))?;
            if workspace_policy(&path)? != data.policy
                || !observation_ready(&observation, &json!(revision))
                || data.value["rosterRevision"] != revision
                || data.value["state"] != "filePreview"
                || data.value["manualLoadRequired"] != true
                || data.value["gameChanged"] != false
                || data.value["policyRevision"] != data.policy["revision"]
            {
                return Err("AI taktik incelemesi güncel çalışma alanıyla eşleşmiyor.".into());
            }
            Ok(Response::AiTacticReview {
                data,
                revision,
                turn: id,
                scope,
                host,
            })
        })
    }
    fn begin_ai_cancel(&mut self, config: &Config, turn: i64) -> Result<()> {
        if self.ai.cancel_receiver.is_some() {
            return Err("Durdurma isteğinin sonucu bekleniyor.".into());
        }
        let revision = self.local_revision()?;
        let path = config.bridge.clone();
        let (sender, receiver) = mpsc::sync_channel(1);
        std::thread::Builder::new()
            .name("fm27-ai-stop".into())
            .spawn(move || {
                let result = catch_unwind(AssertUnwindSafe(|| {
                    guarded_read(&path, "cancel", json!({"turnId":turn}))?;
                    Self::ai_read_state(&path, &revision)
                }))
                .unwrap_or_else(|_| Err("Durdurma sonucunun durumu alınamadı.".into()));
                let _ = sender.send(result);
            })
            .map_err(|_| "Durdurma isteği başlatılamadı.")?;
        self.ai.cancel_receiver = Some(receiver);
        self.ai.cancel_requested = Some(turn);
        Ok(())
    }
    fn ai_event(&mut self, event: usize, config: &Config) -> Result<()> {
        match event {
            1400 => return self.review_ai_edit(config),
            1401 => {
                self.templates.tab = 5;
                self.navigation_state.go(Screen::Templates);
                return self.render_screen();
            }
            1402 => {
                if !self.ai_edit_review_current() {
                    return Err("Editör taslağı güncel değil. Sohbetteki tamamlanmış yanıtı yeniden incele.".into());
                }
                self.start_template_plan(self.ai.edit_review["plan"].clone(), PlanOrigin::AiEdits)?;
                return self.render_screen();
            }
            1403 => {
                self.ai.edit_review = Value::Null;
                self.ai.edit_policy = Value::Null;
                self.ai.reviewed_edit_turn = None;
                if let Some(stage) = self
                    .templates
                    .staging
                    .as_mut()
                    .filter(|stage| stage.origin == PlanOrigin::AiEdits)
                {
                    stage.active = false;
                    stage.items.clear();
                    stage.message = Some(
                        "AI incelemesi bırakıldı; sepete önceden eklenenler korunuyor.".into(),
                    );
                }
                return self.render_screen();
            }
            56 => {
                if self.ai.action_receiver.is_some()
                    || self.ai.pending.is_some()
                    || self.conversation["busy"] == true
                {
                    return Err(
                        "İstek türünü değiştirmeden önce mevcut yanıtı tamamla veya durdur.".into(),
                    );
                }
                self.ai.purpose = self.ai.purpose.next(self.policy["editorEnabled"] == true);
            }
            57 => self.review_ai_tactic(config)?,
            11 => {
                self.ai.failures = 0;
                self.ai.error = None;
                self.begin_ai_poll(config)?;
            }
            33 => {
                let turn = self.conversation["activeTurnId"]
                    .as_i64()
                    .filter(|id| *id > 0)
                    .ok_or("Durdurulacak etkin yanıt bulunmuyor.")?;
                if self.ai.cancel_requested == Some(turn) {
                    return Ok(());
                }
                self.begin_ai_cancel(config, turn)?;
                self.ai.cancel_requested = Some(turn);
            }
            34 => {
                if self.conversation["busy"] == true || self.ai.pending.is_some() {
                    return Err(
                        "Modeli değiştirmeden önce asistan isteğinin sonucunu bekle.".into(),
                    );
                }
                let models = self.conversation["models"]
                    .as_array()
                    .cloned()
                    .unwrap_or_default();
                let choices: Vec<_> = std::iter::once(None)
                    .chain(
                        models
                            .iter()
                            .filter_map(|m| {
                                m["id"].as_str().filter(|id| {
                                    !id.is_empty()
                                        && id.len() <= 160
                                        && !id.chars().any(char::is_control)
                                })
                            })
                            .map(|id| Some(id.to_owned())),
                    )
                    .collect();
                let index = choices
                    .iter()
                    .position(|choice| *choice == self.ai.model_candidate)
                    .unwrap_or(0);
                self.ai.model_candidate = choices[(index + 1) % choices.len()].clone();
            }
            35 => {
                if self.conversation["busy"] == true || self.ai.pending.is_some() {
                    return Err(
                        "Modeli değiştirmeden önce asistan isteğinin sonucunu bekle.".into(),
                    );
                }
                if self.ai.model_candidate.as_ref().is_some_and(|id| {
                    !self.conversation["models"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .any(|model| model["id"] == *id)
                }) {
                    return Err(
                        "Seçilen model güncel hesap listesinde bulunmuyor. Model listesini yenile."
                            .into(),
                    );
                }
                let scope = self.conversation["scope"]
                    .as_str()
                    .ok_or("Önce sohbeti güncelle.")?
                    .to_owned();
                self.begin_ai_action(
                    config,
                    AiAction::Model,
                    "setModel",
                    json!({"scope":scope,"model":self.ai.model_candidate}),
                )?;
            }
            36 => self.begin_ai_action(config, AiAction::Catalog, "aiStatus", json!({}))?,
            37 => {
                let total = self.conversation["messages"].as_array().map_or(0, Vec::len);
                self.ai.messages_offset =
                    (self.ai.messages_offset + 12).min(total.saturating_sub(1) / 12 * 12);
                self.ai.saved_scroll = 0.0;
                self.ai.follow = false;
                self.ai.skip_scroll_capture = true;
                self.ai.last_drawn = Value::Null;
            }
            38 => {
                self.ai.messages_offset = self.ai.messages_offset.saturating_sub(12);
                self.ai.saved_scroll = 0.0;
                self.ai.follow = false;
                self.ai.skip_scroll_capture = true;
                self.ai.last_drawn = Value::Null;
            }
            39 => {
                self.ai.messages_offset = 0;
                self.ai.follow = true;
                self.ai.skip_scroll_capture = true;
                self.ai.last_drawn = Value::Null;
            }
            _ => {}
        }
        self.refresh_chat_widgets()
    }
    fn clear_ai_widgets(&mut self) {
        for handle in self.ai.feed_handles.drain(..) {
            self.ui.forget_owned(handle);
            let _ = self.runtime.release(handle);
        }
        self.ai.feed = None;
        self.ai.scroll = None;
        self.ai.status = None;
        self.ai.send = None;
        self.ai.stop = None;
        self.ai.model = None;
        self.ai.model_apply = None;
        self.ai.catalog = None;
        self.ai.actual_model = None;
        self.ai.catalog_label = None;
        self.ai.mode_button = None;
        self.ai.mode_buttons.clear();
        self.ai.tactic_review_button = None;
        self.ai.edit_review_button = None;
        self.ai.last_drawn = Value::Null;
        self.ai.restore_frames = 0;
        self.ai.skip_scroll_capture = true;
    }
    fn ai_scroller(&mut self) -> Result<Option<P>> {
        let Some(handle) = self.ai.scroll else {
            return Ok(None);
        };
        let scroll = self.runtime.object(handle)?;
        let class = self
            .ui
            .class(&self.runtime, UI_IMAGE, "UnityEngine.UIElements.ScrollView")?;
        let method = self.ui.method(
            &mut self.runtime,
            class,
            "get_verticalScroller",
            &[],
            "UnityEngine.UIElements.Scroller",
            false,
        )?;
        Ok(Some(self.runtime.invoke(method, scroll, &mut [])?))
    }
    fn save_ai_scroll(&mut self) -> Result<()> {
        if let Some(scroller) = self.ai_scroller()? {
            if let (Ok(value), Ok(high)) = (
                self.scroller_value(scroller, "get_value"),
                self.scroller_value(scroller, "get_highValue"),
            ) {
                self.ai.saved_scroll = value;
                self.ai.follow = high - value <= 20.0;
            }
        }
        Ok(())
    }
    fn restore_ai_scroll(&mut self) -> Result<()> {
        if self.ai.restore_frames == 0 {
            return Ok(());
        }
        let Some(scroller) = self.ai_scroller()? else {
            return Ok(());
        };
        self.ai.restore_frames -= 1;
        let Ok(high) = self.scroller_value(scroller, "get_highValue") else {
            self.ai.restore_frames = 0;
            return Ok(());
        };
        if high == 0.0 && self.ai.restore_frames > 0 {
            return Ok(());
        }
        let class = self
            .ui
            .class(&self.runtime, UI_IMAGE, "UnityEngine.UIElements.Scroller")?;
        let method = self.ui.method(
            &mut self.runtime,
            class,
            "set_value",
            &["System.Single"],
            "System.Void",
            false,
        )?;
        let mut value = if self.ai.follow {
            high
        } else {
            self.ai.saved_scroll.min(high)
        };
        self.runtime
            .invoke(method, scroller, &mut [(&mut value as *mut f32).cast()])?;
        self.ai.restore_frames = 0;
        Ok(())
    }
    fn draw_chat_feed(&mut self, parent: P) -> Result<()> {
        let conversation = self.conversation.clone();
        let messages = conversation["messages"]
            .as_array()
            .cloned()
            .unwrap_or_default();
        if messages.is_empty() {
            self.paragraph(
                parent,
                "Takımın hakkında bir soru sor. Yanıt burada, oyun içindeki bu sayfada görünecek.",
            )?;
        }
        for message in messages
            .iter()
            .rev()
            .skip(self.ai.messages_offset)
            .take(12)
            .collect::<Vec<_>>()
            .into_iter()
            .rev()
        {
            let role = if message["role"] == "user" {
                "Sen"
            } else {
                "Asistan"
            };
            let state = match message["state"].as_str() {
                Some("pending") => " · hazırlanıyor",
                Some("failed") => " · tamamlanamadı",
                Some("interrupted") => " · durduruldu",
                _ => "",
            };
            let box_ = self.create(ELEMENT, Some(parent))?;
            self.ui.color(
                &mut self.runtime,
                box_,
                "backgroundColor",
                if message["role"] == "user" {
                    [0.62, 0.28, 0.18]
                } else {
                    [0.62, 0.18, 0.13]
                },
            )?;
            for property in ["paddingLeft", "paddingRight", "paddingTop", "paddingBottom"] {
                self.ui
                    .number(&mut self.runtime, box_, property, 12.0, true)?;
            }
            self.ui
                .number(&mut self.runtime, box_, "marginBottom", 12.0, true)?;
            self.heading(box_, &format!("{role}{state}"))?;
            if message["purpose"] == "tactics"
                && message["state"] == "complete"
                && message["draftAvailable"] == true
            {
                self.paragraph(box_,"Taktik yanıtı tamamlandı. Yapılandırılmış taslağı oyunun gerçek seçenekleriyle görmek için Son taktik taslağını incele’yi kullan.")?;
            } else if message["purpose"] == "edits"
                && message["state"] == "complete"
                && message["draftAvailable"] == true
            {
                self.paragraph(box_,"Editör taslağı tamamlandı. Son editör taslağını incele ile oyuncuları, alanları ve önerilen değişiklikleri gözden geçir. İnceleme ve sepete alma oyunu değiştirmez.")?;
            } else if message["state"] != "pending" {
                self.paragraph(box_, message["text"].as_str().unwrap_or(""))?;
            }
        }
        let active_pending = conversation["activeTurnId"].as_i64().is_some_and(|turn| {
            messages.iter().any(|message| {
                message["id"].as_i64() == Some(turn)
                    && message["role"] == "assistant"
                    && message["state"] == "pending"
            })
        });
        let active_purpose = conversation["activeTurnId"]
            .as_i64()
            .map(|turn| {
                messages
                    .iter()
                    .find(|message| message["id"].as_i64() == Some(turn))
                    .and_then(|message| match message["purpose"].as_str() {
                        Some("tactics") => Some(AiPurpose::Tactics),
                        Some("edits") => Some(AiPurpose::Edits),
                        _ => None,
                    })
                    .or_else(|| {
                        self.ai
                            .pending
                            .as_ref()
                            .filter(|pending| {
                                pending.turn == Some(turn)
                                    && conversation["scope"] == pending.scope
                                    && self.policy["hostInstance"] == pending.host
                            })
                            .map(|pending| pending.purpose)
                    })
                    .unwrap_or(AiPurpose::Chat)
            })
            .unwrap_or(AiPurpose::Chat);
        if self.ai.messages_offset == 0 && active_pending && active_purpose != AiPurpose::Chat {
            self.paragraph(parent,if active_purpose==AiPurpose::Tactics {"Taktik dosyası hazırlanıyor. Tamamlandığında inceleyip Tactics klasörüne kaydedebilirsin."} else {"Editör taslağı hazırlanıyor. Tamamlandığında ayrı önizlemede incelenebilecek; oyuna otomatik uygulanmaz."})?;
        }
        if self.ai.messages_offset == 0 && active_pending && active_purpose == AiPurpose::Chat {
            if let Some(live) = conversation["live"]
                .as_str()
                .filter(|text| !text.is_empty())
            {
                self.heading(parent, "Asistan · yanıt geliyor")?;
                self.paragraph(parent, live)?;
            }
        }
        Ok(())
    }
    fn refresh_chat_widgets(&mut self) -> Result<()> {
        if self.page.is_none() || self.navigation_state.current != Screen::Chat {
            return Ok(());
        }
        let busy = self.conversation["busy"] == true;
        let status = if let Some(error) = self
            .ai
            .error
            .as_deref()
            .or_else(|| self.conversation["error"].as_str())
        {
            format!("Bağlantı: {error} Otomatik mesaj tekrarı yapılmaz.")
        } else if matches!(
            self.ai.action,
            Some(AiAction::Send | AiAction::TacticSend | AiAction::EditSend)
        ) {
            "Mesaj gönderiliyor; kabul durumu bekleniyor…".into()
        } else if let Some(pending) = &self.ai.pending {
            if pending.turn.is_some() {
                "Mesaj kabul edildi; yanıtın tamamlanması bekleniyor…".into()
            } else {
                "Gönderim sonucu doğrulanıyor. Aynı mesaj yeniden gönderilmeyecek.".into()
            }
        } else if busy {
            if self.ai.cancel_requested == self.conversation["activeTurnId"].as_i64() {
                "Yanıt durduruluyor…".into()
            } else {
                "Asistan yanıt hazırlıyor…".into()
            }
        } else if self.conversation["messages"]
            .as_array()
            .and_then(|m| m.last())
            .is_some_and(|m| m["state"] == "complete" && m["role"] == "assistant")
        {
            "Yanıt tamamlandı · yeni bir mesaj yazabilirsin.".into()
        } else if self.conversation["messages"]
            .as_array()
            .and_then(|m| m.last())
            .is_some_and(|m| m["state"] == "failed")
        {
            "Yanıt tamamlanamadı. Açıklamayı konuşmada görebilirsin.".into()
        } else if self.conversation["messages"]
            .as_array()
            .and_then(|m| m.last())
            .is_some_and(|m| m["state"] == "interrupted")
        {
            "Yanıt durduruldu. Yeni bir mesaj yazabilirsin.".into()
        } else if self.conversation.is_null() {
            "Sohbetin güncel durumu bekleniyor…".into()
        } else {
            "Sohbet hazır.".into()
        };
        if let Some(handle) = self.ai.status {
            let object = self.runtime.object(handle)?;
            self.ui.text(&mut self.runtime, object, &status)?;
        }
        if let Some(handle) = self.ai.actual_model {
            let object = self.runtime.object(handle)?;
            self.ui.text(
                &mut self.runtime,
                object,
                &format!(
                    "Etkin model: {}",
                    self.conversation["model"]
                        .as_str()
                        .unwrap_or("Hesabın varsayılan modeli")
                ),
            )?;
        }
        if let Some(handle) = self.ai.catalog_label {
            let object = self.runtime.object(handle)?;
            self.ui.text(
                &mut self.runtime,
                object,
                self.ai.catalog_status["message"].as_str().unwrap_or(
                    if self.conversation["models"]
                        .as_array()
                        .is_none_or(Vec::is_empty)
                    {
                        "Gerçek model seçeneklerini görmek için Model listesini yenile’ye bas."
                    } else {
                        "Seçenekler bağlı hesabın gerçek model listesidir."
                    },
                ),
            )?;
        }
        let ready = self.context_verified
            && self.roster.is_some()
            && !self.refresh_required
            && !self.conversation.is_null();
        for (handle, enabled) in [
            (
                self.ai.send,
                ready
                    && (self.ai.purpose != AiPurpose::Edits
                        || self.policy["editorEnabled"] == true)
                    && !busy
                    && self.ai.pending.is_none()
                    && self.ai.action_receiver.is_none(),
            ),
            (
                self.ai.stop,
                ready
                    && busy
                    && self.ai.cancel_receiver.is_none()
                    && self.ai.cancel_requested != self.conversation["activeTurnId"].as_i64(),
            ),
            (
                self.ai.model,
                ready && !busy && self.ai.pending.is_none() && self.ai.action_receiver.is_none(),
            ),
            (
                self.ai.model_apply,
                ready && !busy && self.ai.pending.is_none() && self.ai.action_receiver.is_none(),
            ),
            (self.ai.catalog, self.ai.action_receiver.is_none()),
        ] {
            if let Some(handle) = handle {
                let object = self.runtime.object(handle)?;
                self.ui.enabled(&mut self.runtime, object, enabled)?;
            }
        }
        if let Some(handle) = self.ai.send {
            let object = self.runtime.object(handle)?;
            self.ui
                .text(&mut self.runtime, object, self.ai.purpose.send_label())?;
        }
        if let Some(handle) = self.ai.mode_button {
            let object = self.runtime.object(handle)?;
            self.ui
                .text(&mut self.runtime, object, self.ai.purpose.label())?;
            self.ui.enabled(
                &mut self.runtime,
                object,
                ready && !busy && self.ai.pending.is_none() && self.ai.action_receiver.is_none(),
            )?;
        }
        for (purpose, handle) in self.ai.mode_buttons.clone() {
            let button = self.runtime.object(handle)?;
            self.selected_button(button, purpose == self.ai.purpose)?;
            self.ui.enabled(
                &mut self.runtime,
                button,
                ready && !busy && self.ai.pending.is_none() && self.ai.action_receiver.is_none(),
            )?;
        }
        let tactic_review_ready = self.ai_tactic_review_ready();
        if let Some(handle) = self.ai.tactic_review_button {
            let object = self.runtime.object(handle)?;
            self.ui.enabled(
                &mut self.runtime,
                object,
                ready
                    && tactic_review_ready
                    && self.receiver.is_none()
                    && self.ai.action_receiver.is_none(),
            )?;
        }
        let edit_review_ready = self.ai_edit_review_ready();
        if let Some(handle) = self.ai.edit_review_button {
            let object = self.runtime.object(handle)?;
            self.ui.enabled(
                &mut self.runtime,
                object,
                ready
                    && edit_review_ready
                    && self.receiver.is_none()
                    && self.ai.action_receiver.is_none(),
            )?;
        }
        if let Some(handle) = self.ai.model {
            let name = self
                .ai
                .model_candidate
                .as_ref()
                .map(|id| {
                    self.conversation["models"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .find(|model| model["id"] == *id)
                        .and_then(|model| model["name"].as_str())
                        .unwrap_or(id)
                        .to_owned()
                })
                .unwrap_or("Hesabın varsayılan modeli".into());
            let object = self.runtime.object(handle)?;
            self.ui
                .text(&mut self.runtime, object, &format!("Model seç: {name} ›"))?;
        }
        if self.ai.feed.is_some() && self.ai.last_drawn != self.conversation {
            if !self.ai.skip_scroll_capture {
                self.save_ai_scroll()?;
            }
            self.ai.skip_scroll_capture = false;
            let feed = self
                .runtime
                .object(self.ai.feed.ok_or("Sohbet alanı hazır değil.")?)?;
            self.ui.element(
                &mut self.runtime,
                feed,
                "Clear",
                &[],
                "System.Void",
                &mut [],
            )?;
            for handle in self.ai.feed_handles.drain(..) {
                self.ui.forget_owned(handle);
                let _ = self.runtime.release(handle);
            }
            let start = self.handles.len();
            let result = self.draw_chat_feed(feed);
            self.ai.feed_handles.extend(self.handles.drain(start..));
            result?;
            self.ai.last_drawn = self.conversation.clone();
            self.ai.restore_frames = 6;
        }
        Ok(())
    }
    fn draw_chat(&mut self, content: P) -> Result<()> {
        self.quiet(
            content,
            "Kadronu bilen Asistan. Bir soru sor veya yeni bir oyun planı hazırla.",
        )?;
        let modes = self.row(content)?;
        self.ui
            .number(&mut self.runtime, modes, "marginTop", 16.0, true)?;
        for (purpose, label, event) in [
            (AiPurpose::Chat, "Sohbet", 2601),
            (AiPurpose::Tactics, "Taktik hazırla", 2602),
            (AiPurpose::Edits, "Editör taslağı", 2603),
        ] {
            if purpose == AiPurpose::Edits && self.policy["editorEnabled"] != true {
                continue;
            }
            let button = self.command_button(modes, label, event)?;
            let handle = self.keep(button)?;
            self.ai.mode_buttons.push((purpose, handle));
        }
        self.command_button(
            modes,
            if self.ai.options_open {
                "Seçenekleri kapat"
            } else {
                "Sohbet seçenekleri"
            },
            2604,
        )?;
        if self.ai.options_open {
            let options = self.panel(content)?;
            let toolbar = self.row(options)?;
            let model = self.command_button(toolbar, "Model seç", 34)?;
            self.ui
                .number(&mut self.runtime, model, "width", 360.0, true)?;
            self.ai.model = Some(self.keep(model)?);
            let apply = self.command_button(toolbar, "Modeli kullan", 35)?;
            self.ai.model_apply = Some(self.keep(apply)?);
            let catalog = self.command_button(toolbar, "Modelleri yenile", 36)?;
            self.ai.catalog = Some(self.keep(catalog)?);
            let actual = self.quiet(options, "")?;
            self.ai.actual_model = Some(self.keep(actual)?);
            let catalog = self.quiet(options, "")?;
            self.ai.catalog_label = Some(self.keep(catalog)?);
            let extras = self.row(options)?;
            self.command_button(extras, "Sohbeti dışa aktar", 960)?;
            self.command_button(extras, "Bağlantıyı yenile", 11)?;
            if self.policy["editorEnabled"] == true {
                self.command_button(extras, "İncelenmiş editör taslağı", 1401)?;
            }
        }
        if self.ai.model_scope != self.conversation["scope"].as_str().unwrap_or("") {
            self.ai.model_scope = self.conversation["scope"].as_str().unwrap_or("").to_owned();
            self.ai.model_candidate = self.conversation["model"].as_str().map(str::to_owned);
        }
        let status = self.quiet(content, "Asistan hazırlanıyor…")?;
        self.ai.status = Some(self.keep(status)?);
        let (scroll, feed) = self.vertical_scroll(content)?;
        self.ai.scroll = Some(self.keep(scroll)?);
        self.ai.feed = Some(self.keep_owned(feed)?);
        self.ui
            .number(&mut self.runtime, scroll, "height", 200.0, true)?;
        self.ui
            .number(&mut self.runtime, scroll, "minHeight", 180.0, true)?;
        self.ui
            .number(&mut self.runtime, scroll, "flexGrow", 1.0, false)?;
        self.ui
            .number(&mut self.runtime, scroll, "marginTop", 12.0, true)?;
        self.ui
            .number(&mut self.runtime, scroll, "marginBottom", 12.0, true)?;
        let reviews = self.row(content)?;
        let review = self.command_button(reviews, "Taktik dosyasını incele", 57)?;
        self.ai.tactic_review_button = Some(self.keep(review)?);
        if self.ai_tactic_review_ready() {
            self.primary(review)?;
        }
        if self.policy["editorEnabled"] == true {
            let review = self.command_button(reviews, "Editör taslağını incele", 1400)?;
            self.ai.edit_review_button = Some(self.keep(review)?);
        }
        self.quiet(
            content,
            match self.ai.purpose {
                AiPurpose::Chat => "Mesajın",
                AiPurpose::Tactics => "Nasıl bir futbol oynamak istiyorsun?",
                AiPurpose::Edits => "Hangi değişiklikleri hazırlayalım?",
            },
        )?;
        let handle = self.input(content, "FM27AssistantChatInput")?;
        self.chat_input = Some(handle);
        let input = self.runtime.object(handle)?;
        let class = self
            .ui
            .class(&self.runtime, UI_IMAGE, "UnityEngine.UIElements.TextField")?;
        let set = self.ui.method(
            &mut self.runtime,
            class,
            "set_multiline",
            &["System.Boolean"],
            "System.Void",
            false,
        )?;
        let mut multiline = true;
        self.runtime
            .invoke(set, input, &mut [(&mut multiline as *mut bool).cast()])?;
        self.ui
            .number(&mut self.runtime, input, "height", 78.0, true)?;
        self.set_input(handle, &self.chat_draft.clone())?;
        let buttons = self.row(content)?;
        self.ui
            .number(&mut self.runtime, buttons, "marginTop", 12.0, true)?;
        let send = self.command_button(buttons, self.ai.purpose.send_label(), 10)?;
        self.primary(send)?;
        self.ai.send = Some(self.keep(send)?);
        let stop = self.command_button(buttons, "Durdur", 33)?;
        self.ai.stop = Some(self.keep(stop)?);
        self.command_button(buttons, "Önceki mesajlar", 37)?;
        self.command_button(buttons, "Daha yeni", 38)?;
        self.command_button(buttons, "Son yanıta git", 39)?;
        self.refresh_chat_widgets()
    }
    fn preferred_move_event(&mut self, event: usize, config: &Config) -> Result<()> {
        match event {
            1770 => self.preferred_moves_picker = !self.preferred_moves_picker,
            1771 => self.preferred_moves_page = self.preferred_moves_page.saturating_sub(8),
            1772 => {
                let count = PREFERRED_MOVES_UI
                    .iter()
                    .filter(|entry| !entry.hidden || self.policy["hiddenInformation"] == true)
                    .count();
                if self.preferred_moves_page + 8 < count {
                    self.preferred_moves_page += 8;
                }
            }
            1800..=1860 => {
                let entry = PREFERRED_MOVES_UI
                    .get(event - 1800)
                    .ok_or("Oyuncu hareketi listesi değişti.")?;
                if entry.hidden && self.policy["hiddenInformation"] != true {
                    return Err("Bu hareketi incelemek için Gizli bilgiler açık olmalı.".into());
                }
                self.preferred_moves_picker = false;
                self.inspect_field(entry.key, config)?;
            }
            1870 | 1871 => {
                self.local_revision()?;
                let field = self.inspection["field"]
                    .as_str()
                    .ok_or("Önce alanı incele.")?;
                if self.policy["editorEnabled"] != true
                    || self.inspection["unit"] != "boolean"
                    || self.inspection["canEdit"] != true
                    || (private_edit(field) && self.policy["hiddenInformation"] != true)
                {
                    return Err("Önce düzenlenebilir açık / kapalı alanı incele.".into());
                }
                let value = if event == 1871 { "true" } else { "false" };
                let input = self.edit_input.ok_or("Düzenleme alanı yeniden açılmalı.")?;
                self.set_input(input, value)?;
                self.edit_draft = Some((self.inspection.clone(), value.into()));
            }
            _ => {}
        }
        Ok(())
    }
    fn draw_preferred_moves(
        &mut self,
        content: P,
        player: &Value,
        editor_picker: bool,
    ) -> Result<()> {
        self.heading(content, "Tercih edilen oyuncu hareketleri")?;
        self.paragraph(content,"Açık ve Kapalı yalnız gözlenen değerlerdir; Bilinmiyor eksik gözlemdir. Bir hareketi değiştirmek antrenman tamamlamaz. Kaydetme ve geri alma oyunun olağan kayıt/bildirim davranışını izler; bunları geri sarmaz.")?;
        let entries: Vec<_> = PREFERRED_MOVES_UI
            .iter()
            .enumerate()
            .filter(|(_, entry)| !entry.hidden || self.policy["hiddenInformation"] == true)
            .collect();
        self.preferred_moves_page = self
            .preferred_moves_page
            .min(entries.len().saturating_sub(1) / 8 * 8);
        let observed = if player["id"].as_u64() == self.selected {
            player.get("preferredMoves").unwrap_or(&Value::Null)
        } else {
            &Value::Null
        };
        for (index, entry) in entries.iter().skip(self.preferred_moves_page).take(8) {
            let row = self.row(content)?;
            self.label(
                row,
                &format!(
                    "{} · {}",
                    entry.label,
                    preferred_move_state(preferred_move_observed(observed, entry.key))
                ),
            )?;
            if self.policy["editorEnabled"] == true {
                let button = self.command_button(
                    row,
                    if editor_picker {
                        "Oyundan incele"
                    } else {
                        "İncele / düzenle"
                    },
                    1800 + index,
                )?;
                self.ui.enabled(
                    &mut self.runtime,
                    button,
                    self.pending_tactic.is_none()
                        && self.pending_staff.is_none()
                        && !self.batch_active
                        && self.receiver.is_none(),
                )?;
            }
        }
        let row = self.row(content)?;
        self.command_button(row, "Önceki hareketler", 1771)?;
        self.label(
            row,
            &format!(
                "{}–{} / {}",
                self.preferred_moves_page + 1,
                (self.preferred_moves_page + 8).min(entries.len()),
                entries.len()
            ),
        )?;
        self.command_button(row, "Sonraki hareketler", 1772)?;
        Ok(())
    }
    fn normal_tactic_draft(&self) -> Value {
        json!({"changes":self.tactics.choices.iter().map(|row|row.choice.clone()).collect::<Vec<_>>(),"explanation":self.tactics.explanation})
    }
    fn normal_tactic_ready(&self) -> bool {
        let draft = self.normal_tactic_draft();
        normal_tactic_application_available()
            && self.pending_tactic.is_none()
            && self.pending_staff.is_none()
            && self.receiver.is_none()
            && !self.batch_active
            && self.context_verified
            && !self.refresh_required
            && !self.resume_needed
            && self.resume_receiver.is_none()
            && response_allowed(&self.tactics.normal_policy, &self.policy)
            && self.tactics.normal_preview["writeEnabled"] == true
            && normal_tactic_draft_supported(&draft)
            && normal_tactic_loaded_draft_supported(&self.tactics.catalog, &draft)
            && self.roster.as_ref().is_some_and(|roster| {
                validate_normal_tactic_preview(
                    &self.tactics.normal_preview,
                    roster.summary["rosterRevision"].as_str().unwrap_or(""),
                    &draft,
                    &self.policy,
                )
                .is_ok()
            })
    }
    fn normal_tactic_journal(&mut self, config: &Config) -> Result<()> {
        let revision = self.local_revision()?;
        let path = config.bridge.clone();
        self.begin(move || {
            let data = guarded_read(
                &path,
                "normalTacticAction",
                json!({"action":"journal","rosterRevision":revision}),
            )?;
            validate_normal_tactic_journal(&data.value)?;
            Ok(Response::NormalTacticJournal { data, revision })
        })?;
        self.tactics.journal_reload = false;
        Ok(())
    }
    fn normal_tactic_commit(&mut self, config: &Config, undo: Option<TacticUndo>) -> Result<()> {
        if !normal_tactic_application_available() {
            return Err(
                "Bu sürümde taktik taslağı hazırlayabilirsin; oyuna uygulama henüz kullanılamıyor."
                    .into(),
            );
        }
        if self.pending_tactic.is_some() || self.pending_staff.is_some() || self.batch_active {
            return Err(
                "Önce devam eden işlemin durumunu doğrula; yeni komut gönderilmedi.".into(),
            );
        }
        let revision = self.local_revision()?;
        if undo.is_none() && !self.normal_tactic_ready() {
            return Err("Önce güncel bir normal taktik önizlemesi gerekli. Uygulama bağlantısı izin vermeden komut gönderilmez.".into());
        }
        if undo
            .as_ref()
            .is_some_and(|token| token.revision != revision)
        {
            return Err("Geri alma başka bir kadroya ait. Güncel taktik geçmişini oku.".into());
        }
        let host = self.policy_authority["hostInstance"]
            .as_str()
            .filter(|host| !host.is_empty())
            .ok_or("Asistan bağlantısı doğrulanamadı.")?
            .to_owned();
        let scope = self.policy["scope"]
            .as_str()
            .ok_or("Taktik çalışma alanı doğrulanamadı.")?
            .to_owned();
        let mut random = [0u8; 16];
        getrandom::fill(&mut random).map_err(|_| "Taktik işlem kimliği hazırlanamadı.")?;
        let id = random
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect::<String>();
        let direction = if undo.is_some() { "undo" } else { "apply" }.to_owned();
        let undo_of = undo.as_ref().map(|token| token.operation.clone());
        let request = if let Some(token) = undo {
            json!({"action":"undo","operationId":id,"undoOf":token.operation,"captureRevision":token.revision})
        } else {
            json!({"action":"apply","operationId":id,"proposal":self.tactics.normal_preview["proposal"],"guard":self.tactics.normal_preview["guard"],"policyRevision":self.tactics.normal_preview["policyRevision"]})
        };
        let path = config.bridge.clone();
        let sent_id = id.clone();
        self.begin_mutation(move || {
            Ok(Response::NormalTacticOutcome {
                id: sent_id,
                result: crate::overlay::bridge_bound(
                    &path,
                    "normalTacticAction",
                    json!({"action":"commit","request":request}),
                ),
            })
        })?;
        self.pending_tactic = Some(PendingTactic {
            id,
            direction,
            undo_of,
            scope,
            host,
        });
        self.tactic_notice = Some(
            "Normal taktik isteği gönderildi. Sonuç doğrulanıyor; istek tekrar gönderilmeyecek."
                .into(),
        );
        self.tactic_publication = false;
        self.discard_projection();
        self.refresh_projection = false;
        self.refresh_required = true;
        self.last_operation = None;
        self.completion_notice = None;
        self.render_screen()
    }
    fn normal_tactic_status(&mut self, config: &Config) -> Result<()> {
        let pending = self
            .pending_tactic
            .as_ref()
            .ok_or("Sonucu beklenen taktik işlemi yok.")?;
        // Status intentionally does not call local_revision: the original
        // confirmed write may already have invalidated or advanced it.
        let id = pending.id.clone();
        let path = config.bridge.clone();
        self.begin_mutation(move || {
            let result = crate::overlay::bridge_bound(
                &path,
                "normalTacticAction",
                json!({"action":"status","operationId":id}),
            );
            Ok(Response::NormalTacticOutcome { id, result })
        })
    }
    fn finish_normal_tactic(
        &mut self,
        id: String,
        result: Result<(Value, String)>,
        config: &Config,
    ) -> Result<()> {
        let Some(pending) = self
            .pending_tactic
            .as_ref()
            .filter(|pending| pending.id == id)
            .cloned()
        else {
            return Ok(());
        };
        let accepted = result.and_then(|(value, host)| {
            validate_normal_tactic_bound_outcome(
                &value,
                &pending,
                &host,
                self.policy_authority["hostInstance"].as_str(),
            )?;
            Ok((value, host))
        });
        let (value, host) = match accepted {
            Ok(value) => value,
            Err(error) => {
                self.refresh_required = true;
                self.refresh_projection = false;
                self.tactic_notice = Some("Taktik sonucu henüz doğrulanamadı. Durumu oku; Uygula veya Geri al isteği tekrar gönderilmez.".into());
                self.message(&error)?;
                self.render_screen()?;
                return Ok(());
            }
        };
        if matches!(value["state"].as_str(), Some("pending" | "indeterminate")) {
            self.tactic_notice=Some("Taktik işleminin sonucu henüz doğrulanmadı. Durumu oku; yeni değişiklik veya Load Game önceki işlem çözülene kadar bekler.".into());
            self.refresh_required = true;
            self.refresh_projection = false;
            return self.render_screen();
        }
        // Only the authenticated matching sealed terminal reply releases the
        // barrier. Old proposal/explanation never enters this public state.
        self.pending_tactic = None;
        let confirmed = value["state"] == "confirmed";
        self.tactic_notice=Some(match value["state"].as_str() {
            Some("confirmed") if pending.direction=="undo"=>"Taktik ayarlarının geri alınması oyundan okunarak doğrulandı. Olağan oyun bildirimleri ve yönetim yenilemeleri geri sarılmaz.",
            Some("confirmed")=>"Normal taktik değişikliği oyundan okunarak doğrulandı. Kariyer dosyasına yazmak için FM’den kaydet.",
            Some("rejected")=>"Taktik isteği uygulanmadı. Aynı komut tekrar gönderilmez; yeni işlem için güncel önizleme hazırla.",
            Some("absent")=>"Bu kimlikle taktik isteği kabul edilmedi ve kimlik kapatıldı. Yeni işlem yeni önizleme ve yeni kimlikle hazırlanır.",
            _=>"Taktik işlemi önceki çalışma alanına ait. Eski komut tekrar gönderilmeyecek.",
        }.into());
        self.discard_projection();
        self.tactics.reload = false;
        self.refresh_projection = false;
        self.tactic_publication = true;
        self.refresh_required = true;
        let refreshed = value["refresh"]["state"] == "refreshed";
        if refreshed {
            let captured_at = value["refresh"]["capturedAt"]
                .as_str()
                .ok_or("Taktik yenileme tarihi eksik.")?
                .to_owned();
            let revision = value["refresh"]["rosterRevision"]
                .as_str()
                .ok_or("Taktik yenileme sürümü eksik.")?
                .to_owned();
            let same = value["refresh"]["sameWorkspace"] == true
                && self.policy_authority["scope"].as_str() == Some(pending.scope.as_str());
            if !same {
                self.navigation_state.home();
                self.selected = None;
                self.offset = 0;
            }
            self.confirmed_capture = Some(ConfirmedCapture {
                summary: json!({"source":"live","capturedAt":captured_at,"rosterRevision":revision}),
                host,
            });
            let purpose = WorkspacePurpose::Publication {
                policy: if same {
                    self.policy_authority.clone()
                } else {
                    Value::Null
                },
                captured_at,
                revision,
            };
            let path = config.bridge.clone();
            let selection = WorkspaceSelection {
                player: self.selected,
                field: None,
            };
            self.render_screen()?;
            if self.page.is_none() {
                self.refresh_projection = true;
                return Ok(());
            }
            return self.begin(move || Ok(workspace_response(&path, purpose, selection)));
        }
        if value["refresh"].is_null() && (!confirmed || value["observation"]["state"] == "ready") {
            // Sealed absence/rejection recovers via stored Rust projection;
            // this is neither a new capture nor a replay of the old action.
            let path = config.bridge.clone();
            let selection = WorkspaceSelection {
                player: self.selected,
                field: None,
            };
            self.render_screen()?;
            if self.page.is_none() {
                self.refresh_projection = true;
                return Ok(());
            }
            return self.begin(move || {
                Ok(workspace_response(
                    &path,
                    WorkspacePurpose::Projection,
                    selection,
                ))
            });
        }
        self.stage = "refreshRequired".into();
        self.render_screen()
    }
    fn normal_tactic_event(&mut self, event: usize, config: &Config) -> Result<()> {
        match event {
            1600 => {
                if self.pending_tactic.is_some()
                    || self.pending_staff.is_some()
                    || self.batch_active
                {
                    return Err("Önce mevcut işlemin durumunu doğrula.".into());
                }
                let revision = self.local_revision()?;
                let draft = self.normal_tactic_draft();
                if !normal_tactic_draft_supported(&draft) {
                    return Err("Bu seçim tek talimatlı normal uygulama yolunda desteklenmiyor. Taslağın korundu; oyunun sunduğu desteklenen seçeneklerden tek bir talimat seç.".into());
                }
                if !normal_tactic_loaded_draft_supported(&self.tactics.catalog, &draft) {
                    return Err("Talimatın eksiksiz güncel oyun seçenekleri doğrulanamadı. Taktik seçeneklerini yeniden oku; taslağın korunur.".into());
                }
                if self.tactics.choices.is_empty() {
                    return Err("Önce oyun seçeneklerinden taktik taslağı hazırla.".into());
                }
                let path = config.bridge.clone();
                self.tactics.normal_preview = Value::Null;
                self.tactics.normal_policy = Value::Null;
                self.begin(move || {
                    let data = guarded_read(
                        &path,
                        "normalTacticAction",
                        json!({"action":"preview","rosterRevision":revision,"draft":draft}),
                    )?;
                    validate_normal_tactic_preview(&data.value, &revision, &draft, &data.policy)?;
                    Ok(Response::NormalTacticPreview { data, revision })
                })?;
            }
            1601 => return self.normal_tactic_commit(config, None),
            1602 => return self.normal_tactic_status(config),
            1603 => return self.normal_tactic_journal(config),
            1604 => {
                let revision = self.local_revision()?;
                let token = self
                    .tactics
                    .journal
                    .as_array()
                    .into_iter()
                    .flatten()
                    .find_map(|entry| TacticUndo::from_entry(entry, &revision))
                    .ok_or("Bu kadroda geri alınabilir normal taktik işlemi yok.")?;
                return self.normal_tactic_commit(config, Some(token));
            }
            1605 => self.tactics.journal_offset = self.tactics.journal_offset.saturating_sub(10),
            1606 => {
                if self.tactics.journal_offset + 10
                    < self.tactics.journal.as_array().map_or(0, Vec::len)
                {
                    self.tactics.journal_offset += 10;
                }
            }
            1607 => self.navigation_state.go(Screen::Tactics),
            1610..=1619 => {
                let revision = self.local_revision()?;
                let entry = self
                    .tactics
                    .journal
                    .as_array()
                    .and_then(|rows| rows.get(self.tactics.journal_offset + event - 1610))
                    .ok_or("Taktik geçmişi yenilendi.")?;
                let token = TacticUndo::from_entry(entry, &revision)
                    .ok_or("Bu işlem artık geri alınamıyor. Güncel geçmişi oku.")?;
                return self.normal_tactic_commit(config, Some(token));
            }
            _ => {}
        }
        self.render_screen()
    }
    fn draw_normal_tactic_status(&mut self, content: P) -> Result<()> {
        if let Some(notice) = self.tactic_notice.clone() {
            self.paragraph(content, &notice)?;
        }
        if self.pending_tactic.is_some() {
            self.heading(content, "Taktik işlemi doğrulama bekliyor")?;
            self.paragraph(content,"Önce bu işlemin durumunu doğrula. Yeni oyun okuması veya değişiklik başlatılmaz; istek otomatik tekrarlanmaz.")?;
            let button = self.command_button(content, "Taktik işleminin durumunu oku", 1602)?;
            self.ui
                .enabled(&mut self.runtime, button, self.receiver.is_none())?;
        }
        Ok(())
    }
    fn draw_normal_tactic_controls(&mut self, content: P) -> Result<()> {
        self.heading(content, "Normal taktik işlemi")?;
        self.paragraph(content,"Bu sürümde oyunun sunduğu seçeneklerle taktik taslağı hazırlayabilirsin. Taktiği oyuna uygulama ve geri alma henüz kullanılamıyor.")?;
        self.paragraph(content,"Geri alma taktik ayarlarını geri yükler; oyunun olağan yönetim yenilemeleri ve bildirimleri geri sarılmaz.")?;
        let row = self.row(content)?;
        let preview = self.command_button(row, "Uygulama için güncel önizleme", 1600)?;
        let supported = normal_tactic_loaded_draft_supported(
            &self.tactics.catalog,
            &self.normal_tactic_draft(),
        );
        self.ui.enabled(
            &mut self.runtime,
            preview,
            normal_tactic_application_available()
                && self.pending_tactic.is_none()
                && self.pending_staff.is_none()
                && self.receiver.is_none()
                && !self.batch_active
                && supported,
        )?;
        let apply = self.command_button(row, "Taktiği uygula", 1601)?;
        let ready = self.normal_tactic_ready();
        self.ui.enabled(&mut self.runtime, apply, ready)?;
        let preview = self.tactics.normal_preview.clone();
        if normal_tactic_application_available() && !preview.is_null() {
            self.paragraph(content,if preview["writeEnabled"]==true{"Önizleme hazır. Uygula’ya bastığında yalnız bu sunucu tarafından doğrulanan plan gönderilir."}else{"Önizleme hazır; uygulama şu anda kapalı."})?;
            for change in preview["changes"].as_array().into_iter().flatten().take(16) {
                self.paragraph(
                    content,
                    &format!(
                        "{} → {}",
                        change["instructionLabel"].as_str().unwrap_or("Talimat"),
                        change["optionLabel"].as_str().unwrap_or("Seçenek")
                    ),
                )?;
            }
            for blocker in preview["blockers"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
                .take(16)
            {
                self.paragraph(content, normal_tactic_blocker_label(blocker))?;
            }
        }
        self.heading(content, "Normal taktik geçmişi")?;
        self.command_button(content, "Taktik geçmişini yenile", 1603)?;
        let revision = self
            .roster
            .as_ref()
            .and_then(|roster| roster.summary["rosterRevision"].as_str())
            .unwrap_or("")
            .to_owned();
        let entries = self.tactics.journal.as_array().cloned().unwrap_or_default();
        if entries.is_empty() {
            self.paragraph(content,"Bu çalışma alanında gösterilebilir normal taktik işlemi yok veya geçmiş henüz okunmadı.")?;
        }
        for (index, entry) in entries
            .iter()
            .skip(self.tactics.journal_offset)
            .take(10)
            .enumerate()
        {
            let row = self.row(content)?;
            self.label(
                row,
                &format!(
                    "{} · {}",
                    if entry["direction"] == "undo" {
                        "Geri alma"
                    } else {
                        "Uygulama"
                    },
                    normal_tactic_state_label(entry["state"].as_str().unwrap_or(""))
                ),
            )?;
            if let Some(text) = entry["proposal"]["explanation"].as_str() {
                self.paragraph(content, text)?;
            }
            if TacticUndo::from_entry(entry, &revision).is_some() {
                let button = self.command_button(row, "Taktiği geri al", 1610 + index)?;
                self.ui.enabled(
                    &mut self.runtime,
                    button,
                    normal_tactic_application_available()
                        && self.pending_tactic.is_none()
                        && self.pending_staff.is_none()
                        && self.receiver.is_none()
                        && !self.batch_active,
                )?;
            }
        }
        if entries.len() > 10 {
            let row = self.row(content)?;
            self.command_button(row, "Önceki işlemler", 1605)?;
            self.command_button(row, "Sonraki işlemler", 1606)?;
        }
        Ok(())
    }
    fn begin_tactics_read(&mut self, config: &Config) -> Result<()> {
        let revision = self.local_revision()?;
        let path = config.bridge.clone();
        self.tactics.reload = false;
        self.begin(move || {
            let data = guarded_read(&path, "tacticFileCatalog", json!({}))?;
            Ok(Response::Tactics { data, revision })
        })
    }
    fn tactic_associations(&self) -> Vec<Value> {
        self.tactics.catalog["observed"]["associations"]
            .as_array()
            .cloned()
            .unwrap_or_default()
    }
    fn tactic_event(&mut self, event: usize, config: &Config) -> Result<()> {
        match event {
            180 => {
                self.navigation_state.go(Screen::Tactics);
                self.begin_tactics_read(config)?;
            }
            181 => self.tactics.association_page = self.tactics.association_page.saturating_sub(16),
            182 => {
                if self.tactics.association_page + 16 < self.tactic_associations().len() {
                    self.tactics.association_page += 16;
                }
            }
            183 => self.tactics.option_page = self.tactics.option_page.saturating_sub(16),
            184 => {
                if self
                    .tactic_associations()
                    .get(self.tactics.association)
                    .and_then(|a| a["options"].as_array())
                    .is_some_and(|options| self.tactics.option_page + 16 < options.len())
                {
                    self.tactics.option_page += 16;
                }
            }
            185 => {
                self.tactics.choices.clear();
                self.tactics.review = Value::Null;
                self.tactics.normal_preview = Value::Null;
                self.tactics.normal_policy = Value::Null;
            }
            186 => {
                if self.tactics.choices.is_empty() {
                    return Err("Önce gerçek oyun seçeneklerinden bir taslak hazırla.".into());
                }
                let revision = self.local_revision()?;
                let proposal = json!({"changes":self.tactics.choices.iter().map(|row|row.choice.clone()).collect::<Vec<_>>(),"explanation":self.tactics.explanation});
                if self.tactics.explanation.trim().is_empty()
                    || self.tactics.explanation.len() > 2048
                {
                    return Err(
                        "Taktik açıklaması boş olamaz; en fazla 2.048 bayt olabilir.".into(),
                    );
                }
                self.tactics.review = Value::Null;
                self.tactics.normal_preview = Value::Null;
                self.tactics.normal_policy = Value::Null;
                let path = config.bridge.clone();
                let expected = proposal.clone();
                self.begin(move || {
                    let data = guarded_read(
                        &path,
                        "tacticReview",
                        json!({"rosterRevision":revision,"proposal":proposal}),
                    )?;
                    let observation =
                        crate::overlay::bridge(&path, "observationStatus", json!({}))?;
                    if workspace_policy(&path)? != data.policy
                        || !observation_ready(&observation, &json!(revision))
                        || data.value["proposal"] != expected
                        || data.value["rosterRevision"] != revision
                        || data.value["state"] != "blocked"
                        || data.value["writeEnabled"] != false
                        || data.value["normalGameAction"] != true
                    {
                        return Err("Taktik incelemesi güncel taslakla eşleşmiyor.".into());
                    }
                    Ok(Response::TacticReview { data, revision })
                })?;
            }
            187 => self.tactics.in_possession = true,
            188 => self.tactics.in_possession = false,
            197 => {
                return Err(
                    "Taktiği uygulama bağlantısı henüz doğrulanmadı. Taslak oyuna gönderilmedi."
                        .into(),
                );
            }
            300..=315 => {
                let index = self.tactics.association_page + event - 300;
                if index < self.tactic_associations().len() {
                    self.tactics.association = index;
                    self.tactics.option_page = 0;
                }
            }
            400..=415 => {
                let associations = self.tactic_associations();
                let association = associations
                    .get(self.tactics.association)
                    .ok_or("Talimat listesi yenilendi.")?;
                let option = association["options"]
                    .as_array()
                    .and_then(|options| options.get(self.tactics.option_page + event - 400))
                    .ok_or("Seçenek listesi yenilendi.")?;
                let id = association["instruction"]["nativeValue"]
                    .as_i64()
                    .filter(|id| (1..=32).contains(id) && ![2, 13, 14].contains(id))
                    .ok_or("Bu talimat taslak sözleşmesinde desteklenmiyor.")?;
                let phase = association["phase"]["nativeValue"]
                    .as_u64()
                    .filter(|id| *id <= 12)
                    .ok_or("Talimatın oyun fazı doğrulanamadı.")?;
                let option_id = option["nativeValue"]
                    .as_u64()
                    .filter(|id| *id <= i32::MAX as u64)
                    .ok_or("Oyun seçeneğinin kimliği doğrulanamadı.")?;
                let key = option["key"]
                    .as_str()
                    .filter(|key| !key.is_empty() && key.len() <= 128)
                    .ok_or("Seçeneğin gerçek anahtarı eksik.")?;
                let instruction_label = association["instruction"]["label"]
                    .as_str()
                    .filter(|label| !label.is_empty())
                    .ok_or("Talimatın oyundaki etiketi okunamadı.")?
                    .to_owned();
                let option_label = option["label"]
                    .as_str()
                    .filter(|label| !label.is_empty())
                    .ok_or("Seçeneğin oyundaki etiketi okunamadı.")?
                    .to_owned();
                let choice = json!({"instruction":{"phase":if self.tactics.in_possession{"inPossession"}else{"outOfPossession"},"instructionId":id,"phaseId":phase},"optionId":option_id,"optionKey":key});
                if self.tactics.in_possession
                    && normal_tactic_group_key(id).is_some()
                    && !normal_tactic_loaded_choice_supported(&self.tactics.catalog, &choice)
                {
                    return Err("Bu talimatın eksiksiz ve tek anlamlı güncel seçenekleri okunamadı. Taktik seçeneklerini yeniden oku.".into());
                }
                let row = TacticDraftRow {
                    choice,
                    instruction_label,
                    option_label,
                };
                if let Some(index) = self
                    .tactics
                    .choices
                    .iter()
                    .position(|old| old.choice["instruction"] == row.choice["instruction"])
                {
                    self.tactics.choices[index] = row;
                } else if self.tactics.choices.len() < 16 {
                    self.tactics.choices.push(row);
                } else {
                    return Err("Taktik taslağı en fazla 16 talimat içerebilir.".into());
                }
                self.tactics.review = Value::Null;
                self.tactics.normal_preview = Value::Null;
                self.tactics.normal_policy = Value::Null;
            }
            450..=465 => {
                let index = event - 450;
                if index < self.tactics.choices.len() {
                    self.tactics.choices.remove(index);
                    self.tactics.review = Value::Null;
                    self.tactics.normal_preview = Value::Null;
                    self.tactics.normal_policy = Value::Null;
                }
            }
            _ => {}
        }
        Ok(())
    }
    #[allow(dead_code)] // Retained diagnostic UI; the product uses tactic_file_page.
    fn draw_legacy_tactics(&mut self, content: P) -> Result<()> {
        self.paragraph(content,"Normal taktik planı · Editör kapalıyken de kullanılabilir. Bu sayfadaki seçimler taslaktır; oyuncu özelliklerini veya maliyeyi değiştirmez.")?;
        if self.tactics.origin_ai {
            self.paragraph(content,"Bu taslak tamamlanmış AI yanıtından, oyunun gerçek seçenekleriyle incelendi. Düzenledikten sonra yeniden incele; yeni bir komut otomatik gönderilmez.")?;
        }
        self.command_button(
            content,
            "Taktik gözlemlerini ve seçenekleri yeniden oku",
            180,
        )?;
        self.heading(content, "Oyundaki mevcut taktik")?;
        if !self.tactics.readiness.is_null() {
            self.paragraph(content,"Uygulama uygunluğu yalnız güncel normal işlem önizlemesiyle belirlenir. Aktif maç taktiği bu gözlemden çıkarılmaz.")?;
        }

        let snapshot = self.tactics.snapshot.clone();
        self.heading(content, "Kayıtlı takım taktiği")?;
        if let Some((slot, label)) = stored_tempo_label(&snapshot, &self.tactics.catalog) {
            self.paragraph(content, &format!("Kayıtlı slot: {slot} · Tempo: {label}"))?;
            self.paragraph(content,"Bu, takımın kayıtlı taktik seçimidir. Maçta aktif taktik, oyuncu rolleri ve uygulanabilir tüm talimatlar henüz doğrulanmadı.")?;
        } else {
            self.paragraph(content,"Kayıtlı takım taktiği henüz doğrulanamadı. Taktik gözlemlerini ve gerçek oyun seçeneklerini yeniden okuyabilirsin.")?;
        }
        self.paragraph(content,"Aşağıdaki arayüz gözlemleri adaydır; kayıtlı seçim veya maçta aktif taktik olarak kullanılmaz.")?;
        if snapshot.is_null() {
            self.paragraph(content, "Oyun taktiğinin güncel gözlemleri henüz okunmadı.")?;
        }
        for (index, candidate) in snapshot["candidates"]
            .as_array()
            .into_iter()
            .flatten()
            .take(4)
            .enumerate()
        {
            self.heading(
                content,
                &format!(
                    "Aday gözlem {} · {}",
                    index + 1,
                    if candidate["phase"] == "inPossession" {
                        "Topa sahipken"
                    } else {
                        "Top rakipteyken"
                    }
                ),
            )?;
            for (key, label) in [
                ("slotName", "Slot adı"),
                ("formationName", "Diziliş adı"),
                ("mentalityName", "Mentalite adı"),
            ] {
                self.paragraph(
                    content,
                    &format!(
                        "{label}: {}",
                        candidate[key]
                            .as_str()
                            .filter(|s| !s.is_empty())
                            .unwrap_or("Okunamadı")
                    ),
                )?;
            }
            for instruction in candidate["instructionObservations"]
                .as_array()
                .into_iter()
                .flatten()
                .take(32)
            {
                if let Some(label) = instruction["label"]
                    .as_str()
                    .filter(|label| !label.is_empty())
                {
                    self.paragraph(content, &format!("Gözlenen seçenek: {label}"))?;
                }
            }
        }
        self.paragraph(
            content,
            "Oyuncu rolleri ve aktif taktiğe ait seçilebilir talimatlar henüz doğrulanmadı.",
        )?;
        self.heading(content, "Gerçek oyun seçenekleriyle taslak oluştur")?;
        let row = self.row(content)?;
        self.command_button(
            row,
            if self.tactics.in_possession {
                "✓ Topa sahipken"
            } else {
                "Topa sahipken"
            },
            187,
        )?;
        self.command_button(
            row,
            if self.tactics.in_possession {
                "Top rakipteyken"
            } else {
                "✓ Top rakipteyken"
            },
            188,
        )?;
        self.paragraph(content,"Bu iki başlık taslak niyetini belirtir. Oyunun o anda bu seçeneğe izin verdiği anlamına gelmez.")?;
        let associations = self.tactic_associations();
        if associations.is_empty() {
            self.paragraph(content,"Bu oturumun oyundan okunmuş seçenek listesi hazır değil. Şema adları seçim olarak sunulmaz; yeniden okuma tamamlanmalı.")?;
        }
        for (index, association) in associations
            .iter()
            .skip(self.tactics.association_page)
            .take(16)
            .enumerate()
        {
            let label = association["instruction"]["label"]
                .as_str()
                .filter(|s| !s.is_empty());
            let button = self.command_button(
                content,
                &format!(
                    "{}{}",
                    if self.tactics.association_page + index == self.tactics.association {
                        "✓ "
                    } else {
                        ""
                    },
                    label.unwrap_or("Talimatın oyun etiketi okunamadı")
                ),
                300 + index,
            )?;
            self.ui
                .enabled(&mut self.runtime, button, label.is_some())?;
        }
        if !associations.is_empty() {
            let row = self.row(content)?;
            self.command_button(row, "Önceki talimatlar", 181)?;
            self.label(
                row,
                &format!(
                    "{}–{} / {}",
                    self.tactics.association_page + 1,
                    (self.tactics.association_page + 16).min(associations.len()),
                    associations.len()
                ),
            )?;
            self.command_button(row, "Sonraki talimatlar", 182)?;
        }
        if let Some(association) = associations.get(self.tactics.association) {
            self.heading(
                content,
                association["instruction"]["label"]
                    .as_str()
                    .unwrap_or("Etiket okunamadı"),
            )?;
            self.paragraph(
                content,
                &format!(
                    "Alt faz: {}",
                    association["phase"]["label"]
                        .as_str()
                        .unwrap_or("Oyundaki adı okunamadı")
                ),
            )?;
            let mut supported = association["instruction"]["nativeValue"]
                .as_i64()
                .is_some_and(|id| (1..=32).contains(&id) && ![2, 13, 14].contains(&id))
                && association["phase"]["nativeValue"]
                    .as_u64()
                    .is_some_and(|id| id <= 12);
            if self.tactics.in_possession
                && association["instruction"]["nativeValue"]
                    .as_i64()
                    .is_some_and(|id| normal_tactic_group_key(id).is_some())
            {
                supported &= association["options"]
                    .as_array()
                    .and_then(|options| options.first())
                    .is_some_and(|option| {
                        let choice = json!({"instruction":{"phase":"inPossession","instructionId":association["instruction"]["nativeValue"],"phaseId":association["phase"]["nativeValue"]},"optionId":option["nativeValue"],"optionKey":option["key"]});
                        normal_tactic_loaded_choice_supported(&self.tactics.catalog, &choice)
                    });
            }
            if !supported {
                self.paragraph(content, "Bu talimat şu an taslağa eklenemiyor.")?;
            }
            for (index, option) in association["options"]
                .as_array()
                .into_iter()
                .flatten()
                .skip(self.tactics.option_page)
                .take(16)
                .enumerate()
            {
                let label = option["label"].as_str().filter(|label| !label.is_empty());
                let button = self.command_button(
                    content,
                    &format!(
                        "{} · Taslağa ekle",
                        label.unwrap_or("Oyun etiketi okunamadı")
                    ),
                    400 + index,
                )?;
                self.ui.enabled(
                    &mut self.runtime,
                    button,
                    supported
                        && option["nativeValue"]
                            .as_u64()
                            .is_some_and(|id| id <= i32::MAX as u64)
                        && label.is_some()
                        && association["instruction"]["label"].as_str().is_some(),
                )?;
                if let Some(description) = option["description"].as_str().filter(|s| !s.is_empty())
                {
                    self.paragraph(content, description)?;
                }
            }
            let row = self.row(content)?;
            self.command_button(row, "Önceki seçenekler", 183)?;
            self.command_button(row, "Sonraki seçenekler", 184)?;
        }
        self.heading(
            content,
            &format!(
                "Taktik taslağın · {} / 16 talimat",
                self.tactics.choices.len()
            ),
        )?;
        for (index, row) in self.tactics.choices.clone().iter().enumerate() {
            let line = self.row(content)?;
            self.label(
                line,
                &format!(
                    "{} · {} → {}",
                    if row.choice["instruction"]["phase"] == "inPossession" {
                        "Topa sahipken"
                    } else {
                        "Top rakipteyken"
                    },
                    row.instruction_label,
                    row.option_label
                ),
            )?;
            self.command_button(line, "Çıkar", 450 + index)?;
        }
        self.label(content, "Taslak açıklaması")?;
        let input = self.input(content, "FM27AssistantTacticExplanation")?;
        self.tactics.input = Some(input);
        self.set_input(input, &self.tactics.explanation.clone())?;
        let row = self.row(content)?;
        let review = self.command_button(row, "Taslağı güncel seçeneklerle incele", 186)?;
        self.ui
            .enabled(&mut self.runtime, review, !self.tactics.choices.is_empty())?;
        self.command_button(row, "Taslağı temizle", 185)?;
        self.draw_normal_tactic_controls(content)?;
        let review = self.tactics.review.clone();
        if review["state"] == "blocked" {
            self.heading(content, "Taslak incelendi · oyuna uygulanmadı")?;
            for choice in review["changes"].as_array().into_iter().flatten().take(16) {
                self.paragraph(
                    content,
                    &format!(
                        "{} → {}",
                        choice["instructionLabel"]
                            .as_str()
                            .unwrap_or("Oyun etiketi okunamadı"),
                        choice["optionLabel"]
                            .as_str()
                            .unwrap_or("Oyun etiketi okunamadı")
                    ),
                )?;
            }
            for reason in review["blockers"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
                .take(16)
            {
                self.paragraph(content, reason)?;
            }
        }
        self.paragraph(content,"Taktik taslağı otomatik uygulanmaz. Önizleme, açık Uygula seçimi ve doğrulanmış sonuç ayrı adımlardır.")
    }
    fn template_fields() -> Vec<&'static str> {
        [
            "conditionPercent",
            "currentAbility",
            "potentialAbility",
            "keepHistoryAfterRetirement",
            "clubBalance",
            "clubTransferBudget",
            "clubWeeklyWageBudget",
        ]
        .into_iter()
        .chain(EDIT_ATTRIBUTES.iter().copied())
        .chain(POSITION_EDIT_FIELDS.iter().copied())
        .chain(REPUTATION_EDIT_FIELDS.iter().copied())
        .chain(HEALTH_PERSONAL_EDIT_FIELDS.iter().copied())
        .chain(CLUB_PROFILE_EDIT_FIELDS.iter().copied())
        .chain(CONTRACT_EDIT_FIELDS.iter().copied())
        .chain(std::iter::once(SHARPNESS_EDIT_FIELD))
        .chain(std::iter::once(MORALE_EDIT_FIELD))
        .chain(PREFERRED_MOVES_UI.iter().map(|entry| entry.key))
        .collect()
    }
    fn template_unit(field: &str) -> Result<&'static str> {
        Ok(match field {
            "keepHistoryAfterRetirement" => "boolean",
            field if preferred_move_ui(field).is_some() => "boolean",
            "conditionPercent" => "conditionPercent",
            "fatigue" => "fatigue",
            "heightCm" => "centimetres",
            "matchSharpnessPercent" => "sharpnessPercent",
            "morale" => "moraleLevel",
            "playerWeeklyWage" => "weeklyWageGbp",
            "contractEndDate" => "calendarDate",
            "clubTrainingFacilities"
            | "clubYouthFacilities"
            | "clubYouthCoaching"
            | "clubYouthRecruitment"
            | "clubYouthImportance"
            | "clubCorporateFacilities" => "facilityLevel",
            "clubReputation" => "reputation",
            "currentAbility" | "potentialAbility" => "ability",
            "clubBalance" | "clubTransferBudget" => "moneyGbp",
            "clubWeeklyWageBudget" => "weeklyWageGbp",
            field if EDIT_ATTRIBUTES.contains(&field) => "attribute",
            field if POSITION_EDIT_FIELDS.contains(&field) => "positionProficiency",
            field if REPUTATION_EDIT_FIELDS.contains(&field) => "reputation",
            _ => return Err("Bu şablon alanı desteklenmiyor.".into()),
        })
    }
    fn template_call(
        &mut self,
        config: &Config,
        kind: TemplateReply,
        method: &'static str,
        mut params: Value,
        persistent: bool,
    ) -> Result<()> {
        if self.policy["editorEnabled"] != true {
            return Err("Şablonlar için Editör açık olmalı.".into());
        }
        let revision = self.local_revision()?;
        params["rosterRevision"] = json!(revision);
        let path = config.bridge.clone();
        self.begin(move||{
            let mut data=guarded_read(&path,method,params)?;
            if matches!(kind,TemplateReply::Saved|TemplateReply::Deleted) {data=guarded_read(&path,"editTemplates",json!({"rosterRevision":revision}))?;}
            let observation=crate::overlay::bridge(&path,"observationStatus",json!({}))?;
            if workspace_policy(&path)?!=data.policy || !observation_ready(&observation,&json!(revision)) {return Err("Şablon işlemi sonrasında kadro veya tercihler değişti. Listeyi yeniden oku; işlem otomatik tekrarlanmaz.".into());}
            Ok(Response::Template{data,revision,kind})
        })?;
        if persistent {
            self.receiver_kind = PendingKind::LocalWrite;
        }
        self.templates.reload = false;
        Ok(())
    }
    fn selected_template(&self) -> Option<&Value> {
        let id = self.templates.selected.as_deref()?;
        self.templates
            .list
            .as_array()?
            .iter()
            .find(|item| item["id"] == id)
    }
    fn template_event(&mut self, event: usize, config: &Config) -> Result<()> {
        if self.policy["editorEnabled"] != true {
            return Err(
                "Şablonları ve düzenleme planlarını açmak için Editörü etkinleştir.".into(),
            );
        }
        match event {
            500=>{self.navigation_state.go(Screen::Templates);self.template_call(config,TemplateReply::List,"editTemplates",json!({}),false)?;}
            501|502=>{
                let fields:Vec<_>=Self::template_fields().into_iter().filter(|field|!private_edit(field)||self.policy["hiddenInformation"]==true).collect();
                let index=fields.iter().position(|key|*key==self.templates.field).unwrap_or(0);
                self.templates.field=fields[if event==502{(index+1)%fields.len()}else{(index+fields.len()-1)%fields.len()}].into();
            }
            503=>{self.templates.player_offset=self.templates.player_offset.saturating_sub(25);}
            504=>{if self.roster.as_ref().is_some_and(|r|self.templates.player_offset+25<r.players.len()){self.templates.player_offset+=25;}}
            505=>self.templates.picker= !self.templates.picker,
            506=>{
                let field=self.templates.field.clone();
                if field==MORALE_EDIT_FIELD{return Err("Kayıtlı moral gözlemi bu ham düzenleme biriminde doğrulanmadığı için kopyalanamıyor; alanı ayrıca incele.".into());}
                if field==SHARPNESS_EDIT_FIELD{return Err("Maç hazırlığı kaynak kadroda sayısal gözlenmediği için kopyalanamıyor; alanı ayrıca incele.".into());}
                if CONTRACT_EDIT_FIELDS.contains(&field.as_str()){return Err("Sözleşme maaşı ve bitiş tarihi kaynak kadroda bu düzenleme birimleriyle sayısal gözlenmediği için kopyalanamıyor; alanı ayrıca incele.".into());}
                if HEALTH_PERSONAL_EDIT_FIELDS.contains(&field.as_str()){return Err("Yorgunluk ve boy kaynak kadro gözleminde sayısal okunmadığı için kopyalanamıyor; alanı ayrıca inceleyebilirsin.".into());}
                if REPUTATION_EDIT_FIELDS.contains(&field.as_str()){return Err("Ham itibar kadro gözleminde sayısal okunmadığı için kopyalanamıyor; yıldızlar ham puana çevrilmez.".into());}

                if POSITION_EDIT_FIELDS.contains(&field.as_str()){return Err("Pozisyon yatkınlığı kaynak kadro gözleminde sayısal okunmadığı için kopyalanamıyor.".into());}

                if field=="keepHistoryAfterRetirement"||club_edit(&field){return Err("Bu alan oyuncu gözleminden kopyalanamıyor.".into());}
                if self.templates.clone_fields.contains(&field){self.templates.clone_fields.retain(|key|*key!=field);}else if self.templates.clone_fields.len()<16{self.templates.clone_fields.push(field);}else{return Err("En fazla 16 kopyalama alanı seçebilirsin.".into());}
            }
            507=>{self.templates.values.clear();self.templates.preview=Value::Null;}
            508=>{
                let text=self.templates.form.get("value").map(|s|s.trim()).unwrap_or("");
                let unit=Self::template_unit(&self.templates.field)?;
                let value=parse_edit_input(unit,text)?;
                if unit=="positionProficiency" && !value.as_u64().is_some_and(|value|(1..=20).contains(&value)){return Err("Yeni pozisyon yatkınlığı 1–20 olmalı; gözlenen 0 korunur.".into());}
                if unit=="reputation" && !value.as_u64().is_some_and(|value|(1..=10000).contains(&value)){return Err("Yeni ham itibar 1–10000 olmalı; gözlenen 0 korunur.".into());}
                validate_special_target(unit,&value)?;
                validate_contract_target(&self.templates.field,&value,None)?;
                let item=json!({"field":self.templates.field,"value":{"unit":unit,"value":value}});
                if let Some(index)=self.templates.values.iter().position(|old|old["field"]==item["field"]){self.templates.values[index]=item;}else if self.templates.values.len()<16{self.templates.values.push(item);}else{return Err("Bir şablonda en fazla 16 alan olabilir.".into());}
                self.templates.preview=Value::Null;
            }
            509|510=>{
                let mut params=json!({"template":{"name":self.templates.form.get("name").cloned().unwrap_or_default(),"category":self.templates.form.get("category").cloned().unwrap_or_else(||"Oyuncu".into()),"values":self.templates.values}});
                if event==510{params["id"]=json!(self.templates.selected.as_deref().ok_or("Önce kayıtlı bir şablon seç.")?);}
                self.template_call(config,TemplateReply::Saved,"saveEditTemplate",params,true)?;
            }
            511=>{
                let id=self.templates.selected.as_deref().ok_or("Önce bir şablon seç.")?.to_owned();
                self.template_call(config,TemplateReply::Deleted,"deleteEditTemplate",json!({"id":id}),true)?;
            }
            512=>{
                let player=self.selected.ok_or("Önce bir oyuncu profili aç.")?;
                if !self.templates.targets.contains(&player){if self.templates.targets.len()>=16{return Err("En fazla 16 hedef seçebilirsin.".into());}self.templates.targets.push(player);}
            }
            513=>{
                let id=self.templates.selected.as_deref().ok_or("Önce kayıtlı şablon seç.")?.to_owned();
                self.template_call(config,TemplateReply::Preview,"previewEditTemplate",json!({"id":id,"players":self.templates.targets}),false)?;
            }
            514=>self.template_call(config,TemplateReply::Preview,"previewTemplateValues",json!({"values":self.templates.values,"players":self.templates.targets}),false)?,
            515=>self.template_call(config,TemplateReply::Preview,"previewPlayerClone",json!({"source":self.templates.source.ok_or("Önce kaynak oyuncuyu seç.")?,"targets":self.templates.targets,"fields":self.templates.clone_fields}),false)?,
            516|517=>self.template_call(config,TemplateReply::Preview,"previewBuiltinPlan",json!({"kind":if event==516{"fullCondition"}else{"preserveHistory"},"players":self.templates.targets}),false)?,
            518=>{
                self.template_call(config,TemplateReply::Preview,"previewEditCsv",json!({"csv":self.templates.csv}),false)?;
            }
            519=>{if let Some(stage)=self.templates.staging.as_mut(){stage.active=false;stage.message=Some("Kalan alanların incelemesi durduruldu. Sepete eklenenler korunuyor.".into());}},
            520=>{
                self.start_template_plan(self.templates.preview.clone(),PlanOrigin::Templates)?;
            }
            521=>{
                let stage=self.templates.staging.as_mut().ok_or("Devam edecek inceleme bulunmuyor.")?;
                if stage.policy!=self.policy || self.roster.as_ref().is_none_or(|r|r.summary["rosterRevision"]!=stage.revision){return Err("Kadro veya tercihler değişti. Planı yeniden önizle; mevcut sepet korunuyor.".into());}
                stage.active=true;stage.message=None;
            }
            522=>{self.templates.targets.clear();self.templates.preview=Value::Null;},
            525=>{self.templates.csv=std::iter::once("playerId,field,unit,value".to_owned()).chain(self.templates.targets.iter().map(|id|format!("{id},conditionPercent,conditionPercent,100"))).collect::<Vec<_>>().join("\n");},
            526=>self.templates.target_picker= !self.templates.target_picker,
            527=>{if let Some(stage)=self.templates.staging.as_mut(){stage.active=false;stage.items.clear();stage.message=Some("Kalan inceleme bırakıldı. Sepete eklenenler korunuyor.".into());}},
            530..=535=>self.templates.tab=event-530,
            523=>self.templates.list_offset=self.templates.list_offset.saturating_sub(8),
            524=>{if self.templates.list.as_array().is_some_and(|list|self.templates.list_offset+8<list.len()){self.templates.list_offset+=8;}},
            600..=649=>{
                let index=self.templates.player_offset+if event>=625{event-625}else{event-600};
                let player=self.roster.as_ref().and_then(|r|r.players.get(index)).and_then(|p|p["id"].as_u64()).ok_or("Oyuncu listesi yenilendi.")?;
                if event>=625{self.templates.source=Some(player);}else if self.templates.targets.contains(&player){self.templates.targets.retain(|id|*id!=player);}else if self.templates.targets.len()<16{self.templates.targets.push(player);}else{return Err("En fazla 16 hedef seçebilirsin.".into());}
                self.templates.preview=Value::Null;
            }
            650..=657=>{
                let template=self.templates.list.as_array().and_then(|list|list.get(self.templates.list_offset+event-650)).ok_or("Şablon listesi yenilendi.")?;
                self.templates.selected=template["id"].as_str().map(str::to_owned);
                self.templates.values=template["values"].as_array().cloned().unwrap_or_default();
                self.templates.form.insert("name".into(),template["name"].as_str().unwrap_or("").into());self.templates.form.insert("category".into(),template["category"].as_str().unwrap_or("Oyuncu").into());
                self.templates.preview=Value::Null;
            }
            660..=675=>{let index=event-660;if index<self.templates.values.len(){self.templates.values.remove(index);self.templates.preview=Value::Null;}},
            1773=>self.templates.field_offset=self.templates.field_offset.saturating_sub(16),
            1774=>{let total=Self::template_fields().iter().filter(|field|!private_edit(field)||self.policy["hiddenInformation"]==true).count();if self.templates.field_offset+16<total{self.templates.field_offset+=16;}},
            1872|1873=>{
                if Self::template_unit(&self.templates.field)?!="boolean" || (private_edit(&self.templates.field)&&self.policy["hiddenInformation"]!=true){return Err("Önce açık / kapalı bir alan seç.".into());}
                let value=if event==1873{"true"}else{"false"};
                if let Some(input)=self.templates.inputs.get("value").copied(){self.set_input(input,value)?;}
                self.templates.form.insert("value".into(),value.into());
            }
            1700..=1760=>{let entry=PREFERRED_MOVES_UI.get(event-1700).ok_or("Hareket listesi yenilendi.")?;if entry.hidden&&self.policy["hiddenInformation"]!=true{return Err("Bu hareket için Gizli bilgiler açık olmalı.".into());}self.templates.field=entry.key.into();self.templates.picker=false;},
            700..=798=>{let field=Self::template_fields()[event-700];if private_edit(field)&&self.policy["hiddenInformation"]!=true{return Err("Bu alan için Gizli bilgiler açık olmalı.".into());}self.templates.field=field.into();self.templates.picker=false;},
            _=>{}
        }
        Ok(())
    }
    fn start_template_plan(&mut self, preview: Value, origin: PlanOrigin) -> Result<()> {
        if self.batch_active {
            return Err("Önce devam eden toplu kaydı tamamla.".into());
        }
        if self.policy["editorEnabled"] != true {
            return Err("Önce Editörü aç.".into());
        }
        if self
            .templates
            .staging
            .as_ref()
            .is_some_and(|stage| stage.index < stage.items.len())
        {
            return Err("Yarım kalan bir alan incelemesi var. Önce kalanları incele veya Kalan incelemeyi bırak’ı seç; mevcut sepet korunur.".into());
        }
        let revision = self.local_revision()?;
        if preview["rosterRevision"] != revision
            || preview["policyRevision"] != self.policy["revision"]
            || preview["requiresInspection"] != true
        {
            return Err("Önizleme güncel değil. Yeniden önizle.".into());
        }
        let items = preview["items"]
            .as_array()
            .filter(|items| !items.is_empty() && items.len() <= 16)
            .ok_or("Önce bir düzenleme planı önizle.")?
            .clone();
        if items.iter().any(|item| {
            private_edit(item["field"].as_str().unwrap_or(""))
                && self.policy["hiddenInformation"] != true
        }) {
            return Err("Plan gizli alan içeriyor. Güncel bilgi tercihiyle yeniden incele.".into());
        }
        self.templates.staging = Some(TemplateStaging {
            origin,
            total: items.len(),
            items,
            revision,
            policy: self.policy.clone(),
            index: 0,
            added: 0,
            unchanged: 0,
            active: true,
            message: None,
        });
        Ok(())
    }
    fn begin_template_stage(&mut self, config: &Config) -> Result<()> {
        let stage = self
            .templates
            .staging
            .as_ref()
            .filter(|stage| stage.active)
            .ok_or("İnceleme devam etmiyor.")?;
        if stage.index >= stage.items.len() {
            return Ok(());
        }
        if self.policy != stage.policy || self.local_revision()? != stage.revision {
            return Err("İnceleme sırasında kadro veya tercihler değişti.".into());
        }
        let index = stage.index;
        let item = stage.items[index].clone();
        let revision = stage.revision.clone();
        let path = config.bridge.clone();
        self.begin(move || {
            let data = guarded_read(
                &path,
                "gameEdits",
                crate::panel_edits::request(
                    json!({"action":"inspect","playerId":item["playerId"],"field":item["field"]}),
                )?,
            )?;
            let observation = crate::overlay::bridge(&path, "observationStatus", json!({}))?;
            if workspace_policy(&path)? != data.policy
                || !observation_ready(&observation, &json!(revision))
                || data.value["context"]["captureRevision"] != revision
                || data.value["playerId"] != item["playerId"]
                || data.value["field"] != item["field"]
            {
                return Err("Sepete almadan önce oyun alanının güncelliği doğrulanamadı.".into());
            }
            Ok(Response::TemplateStage {
                data,
                revision,
                index,
            })
        })
    }
    fn finish_template_stage(
        &mut self,
        data: Guarded,
        revision: String,
        index: usize,
    ) -> Result<()> {
        let stage = self
            .templates
            .staging
            .as_ref()
            .ok_or("İnceleme planı artık açık değil.")?;
        if !stage.active {
            return Ok(());
        }
        if stage.index != index
            || stage.revision != revision
            || stage.policy != data.policy
            || !response_allowed(&data.policy, &self.policy)
            || self.local_revision()? != revision
        {
            return Err("İnceleme planı kadro veya tercihlerle eşleşmiyor.".into());
        }
        let item = stage.items[index].clone();
        let inspection = data.value;
        let request = match prepared_template_request(&item, &inspection, &self.drafts)? {
            Some(request) => request,
            None => {
                if let Some(stage) = self.templates.staging.as_mut() {
                    stage.index += 1;
                    stage.unchanged += 1;
                }
                return Ok(());
            }
        };
        if self.drafts.len() >= 16 {
            return Err(
                "Sepet 16 alan sınırına ulaştı. Eklenenler korunuyor; kalanlar eklenmedi.".into(),
            );
        }
        if !self.drafts.is_empty() && !same_workspace(&self.draft_policy, &self.policy) {
            return Err("Mevcut sepet başka bir çalışma alanına ait.".into());
        }
        self.drafts.push(CartDraft {
            name: inspection["playerName"].as_str().unwrap_or("Oyuncu").into(),
            request,
        });
        self.draft_policy = self.policy.clone();
        if let Some(stage) = self.templates.staging.as_mut() {
            stage.index += 1;
            stage.added += 1;
        }
        Ok(())
    }
    fn template_button(
        &mut self,
        parent: P,
        label: &str,
        event: usize,
        enabled: bool,
    ) -> Result<()> {
        let button = self.command_button(parent, label, event)?;
        self.ui.enabled(
            &mut self.runtime,
            button,
            enabled && (event == 519 || self.receiver.is_none()),
        )
    }
    fn template_input(&mut self, parent: P, key: &str, label: &str, width: f32) -> Result<()> {
        let box_ = self.create(ELEMENT, Some(parent))?;
        self.ui
            .number(&mut self.runtime, box_, "width", width, true)?;
        self.label(box_, label)?;
        let input = self.input(box_, &format!("FM27AssistantTemplate{key}"))?;
        self.set_input(
            input,
            &self.templates.form.get(key).cloned().unwrap_or_default(),
        )?;
        self.templates.inputs.insert(key.into(), input);
        Ok(())
    }
    fn draw_templates(&mut self, content: P) -> Result<()> {
        if self.policy["editorEnabled"] != true {
            return self.paragraph(content,"Editör kapalı. Şablonlar, kopyalama ve CSV düzenleme planları için Editör tercihlerinden açabilirsin.");
        }
        self.paragraph(content,"Şablon ve önizleme oyunu değiştirmez. Sepete al her alanı oyundan yeniden inceler; gerçek kayıt Taslaklar ve toplu kayıt ekranında yapılır.")?;
        let row = self.row(content)?;
        for (index, label) in [
            "Şablonlar",
            "Oyuncudan kopyala",
            "Hazır planlar",
            "CSV yapıştır",
            "Önizleme ve sepet",
            "AI taslağı",
        ]
        .iter()
        .enumerate()
        {
            self.template_button(
                row,
                &format!(
                    "{}{label}",
                    if self.templates.tab == index {
                        "✓ "
                    } else {
                        ""
                    }
                ),
                530 + index,
                true,
            )?;
        }
        if self.templates.tab == 5 {
            return self.draw_ai_edit_review(content);
        }
        let names = self
            .templates
            .targets
            .iter()
            .map(|id| self.local_player_name(*id))
            .collect::<Vec<_>>()
            .join(", ");
        self.paragraph(
            content,
            &format!(
                "Hedefler ({} /16): {}",
                self.templates.targets.len(),
                if names.is_empty() {
                    "Henüz seçilmedi"
                } else {
                    &names
                }
            ),
        )?;
        let row = self.row(content)?;
        self.template_button(
            row,
            if self.templates.target_picker {
                "Oyuncu seçimini kapat"
            } else {
                "Hedef / kaynak oyuncu seç"
            },
            526,
            true,
        )?;
        self.template_button(
            row,
            "Hedefleri temizle",
            522,
            !self.templates.targets.is_empty(),
        )?;
        self.template_button(
            row,
            "Profili açık oyuncuyu ekle",
            512,
            self.selected.is_some(),
        )?;
        if self.templates.target_picker {
            let players = self
                .roster
                .as_ref()
                .map(|r| r.players.clone())
                .unwrap_or_default();
            for (index, player) in players
                .iter()
                .skip(self.templates.player_offset)
                .take(25)
                .enumerate()
            {
                let id = player["id"].as_u64().unwrap_or(0);
                let row = self.row(content)?;
                self.label(
                    row,
                    &format!("{} · {}", player["name"].as_str().unwrap_or("Oyuncu"), id),
                )?;
                self.template_button(
                    row,
                    if self.templates.targets.contains(&id) {
                        "✓ Hedef"
                    } else {
                        "Hedef seç"
                    },
                    600 + index,
                    true,
                )?;
                self.template_button(
                    row,
                    if self.templates.source == Some(id) {
                        "✓ Kaynak"
                    } else {
                        "Kaynak seç"
                    },
                    625 + index,
                    true,
                )?;
            }
            let row = self.row(content)?;
            self.template_button(row, "Önceki oyuncular", 503, true)?;
            self.template_button(row, "Sonraki oyuncular", 504, true)?;
        }
        match self.templates.tab {
            0 => {
                self.heading(content, "Kayıtlı şablonlar")?;
                self.template_button(content, "Şablon listesini yenile", 500, true)?;
                let list = self.templates.list.as_array().cloned().unwrap_or_default();
                self.paragraph(content,&format!("{} görünür şablon · Gizli alan içerenler yalnız Gizli bilgiler açıkken görünür.",list.len()))?;
                for (index, template) in list
                    .iter()
                    .skip(self.templates.list_offset)
                    .take(8)
                    .enumerate()
                {
                    self.template_button(
                        content,
                        &format!(
                            "{} · {} · {} alan",
                            template["name"].as_str().unwrap_or("Şablon"),
                            template["category"].as_str().unwrap_or("Kategori"),
                            template["values"].as_array().map_or(0, Vec::len)
                        ),
                        650 + index,
                        true,
                    )?;
                }
                let row = self.row(content)?;
                self.template_button(row, "Önceki şablonlar", 523, true)?;
                self.template_button(row, "Sonraki şablonlar", 524, true)?;
                self.heading(content, "Şablon oluştur veya düzenle")?;
                let row = self.row(content)?;
                self.template_input(row, "name", "Şablon adı", 360.0)?;
                self.template_input(row, "category", "Kategori", 260.0)?;
                let row = self.row(content)?;
                self.template_button(
                    row,
                    "Yeni şablon kaydet",
                    509,
                    !self.templates.values.is_empty(),
                )?;
                self.template_button(
                    row,
                    "Seçileni güncelle",
                    510,
                    self.templates.selected.is_some() && !self.templates.values.is_empty(),
                )?;
                self.template_button(
                    row,
                    "Seçili şablonu sil",
                    511,
                    self.templates.selected.is_some(),
                )?;
                let row = self.row(content)?;
                self.template_button(
                    row,
                    "Kayıtlı şablonu hedeflerde önizle",
                    513,
                    self.templates.selected.is_some() && !self.templates.targets.is_empty(),
                )?;
                self.template_button(
                    row,
                    "Bu değerleri hedeflerde önizle",
                    514,
                    !self.templates.values.is_empty() && !self.templates.targets.is_empty(),
                )?;
                self.draw_template_field_picker(content)?;
                self.template_input(
                    content,
                    "value",
                    &format!(
                        "Yeni değer · {}",
                        crate::workspace::unit_label(Self::template_unit(&self.templates.field)?)
                    ),
                    300.0,
                )?;
                if Self::template_unit(&self.templates.field)? == "boolean" {
                    let row = self.row(content)?;
                    self.template_button(row, "Kapalı değerini seç", 1872, true)?;
                    self.template_button(row, "Açık değerini seç", 1873, true)?;
                }
                let row = self.row(content)?;
                self.template_button(row, "Alanı şablona ekle / değiştir", 508, true)?;
                self.template_button(
                    row,
                    "Şablon alanlarını temizle",
                    507,
                    !self.templates.values.is_empty(),
                )?;
                for (index, item) in self.templates.values.clone().iter().enumerate() {
                    let row = self.row(content)?;
                    self.label(
                        row,
                        &format!(
                            "{} → {} ({})",
                            ui_field_label(item["field"].as_str().unwrap_or("")),
                            display_edit_scalar(
                                item["value"]["unit"].as_str().unwrap_or(""),
                                &item["value"]["value"]
                            ),
                            crate::workspace::unit_label(
                                item["value"]["unit"].as_str().unwrap_or("")
                            )
                        ),
                    )?;
                    self.template_button(row, "Alanı çıkar", 660 + index, true)?;
                }
                self.paragraph(content,"Bir şablon en fazla 16 farklı alan taşır. Kulüp maliyesi alanları tek hedef oyuncunun bağlı kulübü üzerinden incelenir.")?;
            }
            1 => {
                self.heading(content, "Oyuncudan seçili alanları kopyala")?;
                self.paragraph(
                    content,
                    &format!(
                        "Kaynak: {}",
                        self.templates
                            .source
                            .map(|id| self.local_player_name(id))
                            .unwrap_or("Henüz seçilmedi".into())
                    ),
                )?;
                self.paragraph(content,"Yalnız kaynak oyuncunun gözlenen değerleri önizlenir. Bilinmeyen bir değer tamamlanmaz; hedefler kaynaktan farklı olmalı.")?;
                self.draw_template_field_picker(content)?;
                self.template_button(
                    content,
                    if self.templates.clone_fields.contains(&self.templates.field) {
                        "Bu alanı kopyalama seçiminden çıkar"
                    } else {
                        "Bu alanı kopyalama seçimine ekle"
                    },
                    506,
                    true,
                )?;
                self.paragraph(
                    content,
                    &format!(
                        "Seçilen alanlar: {}",
                        self.templates
                            .clone_fields
                            .iter()
                            .map(|key| ui_field_label(key))
                            .collect::<Vec<_>>()
                            .join(", ")
                    ),
                )?;
                self.template_button(
                    content,
                    "Kopyalama planını önizle",
                    515,
                    self.templates.source.is_some()
                        && !self.templates.targets.is_empty()
                        && !self.templates.clone_fields.is_empty(),
                )?;
                self.paragraph(content,"Toplam hedef × alan sayısı en fazla 16 olmalı. Bu işlem oyuncu kimliğini veya kayıt dosyasını kopyalamaz.")?;
            }
            2 => {
                self.heading(content, "Hazır düzenleme planları")?;
                self.template_button(
                    content,
                    "Tam kondisyon · hedeflerde önizle",
                    516,
                    !self.templates.targets.is_empty(),
                )?;
                self.paragraph(content,"Tam kondisyon yalnız kondisyonu 100 yapmayı planlar; sakatlıklar bu planın kapsamında değildir.")?;
                self.template_button(
                    content,
                    "Emeklilik geçmişini koru · önizle",
                    517,
                    !self.templates.targets.is_empty(),
                )?;
                self.paragraph(content,"Hedef oyuncuların emeklilik sonrası geçmiş saklama ayarı için ayrı önizleme hazırlanır.")?;
            }
            3 => {
                self.heading(content, "Kapalı CSV biçimiyle önizleme")?;
                self.paragraph(content,"Başlık tam olarak playerId,field,unit,value olmalı. En fazla 16 veri satırı ve 12 KiB. field bu uygulamanın alan anahtarıdır; attribute için değer 1–20, conditionPercent için 1–100 kullanılır.")?;
                self.template_button(
                    content,
                    "Hedeflerden tam kondisyon CSV örneği hazırla",
                    525,
                    !self.templates.targets.is_empty(),
                )?;
                let input = self.input(content, "FM27AssistantEditCsv")?;
                self.templates.csv_input = Some(input);
                let object = self.runtime.object(input)?;
                let class =
                    self.ui
                        .class(&self.runtime, UI_IMAGE, "UnityEngine.UIElements.TextField")?;
                let set = self.ui.method(
                    &mut self.runtime,
                    class,
                    "set_multiline",
                    &["System.Boolean"],
                    "System.Void",
                    false,
                )?;
                let mut multiline = true;
                self.runtime
                    .invoke(set, object, &mut [(&mut multiline as *mut bool).cast()])?;
                self.ui
                    .number(&mut self.runtime, object, "height", 220.0, true)?;
                self.set_input(input, &self.templates.csv.clone())?;
                self.template_button(content, "CSV’yi yalnız önizle", 518, true)?;
                self.paragraph(content,"Bu alan dosya yolu veya komut kabul etmez; satırlar önizlenir ve kaydetmeden önce oyundan tek tek incelenir.")?;
            }
            _ => self.draw_template_preview(content)?,
        }
        Ok(())
    }
    fn draw_template_field_picker(&mut self, content: P) -> Result<()> {
        let row = self.row(content)?;
        self.template_button(row, "‹", 501, true)?;
        let field_label = ui_field_label(&self.templates.field).to_owned();
        self.label(row, &field_label)?;
        self.template_button(row, "›", 502, true)?;
        self.template_button(
            row,
            if self.templates.picker {
                "Alan seçimini kapat"
            } else {
                "Tüm alanlardan seç"
            },
            505,
            true,
        )?;
        if self.templates.picker {
            let fields = Self::template_fields();
            for chunk in fields
                .iter()
                .enumerate()
                .filter(|(_, field)| {
                    !private_edit(field) || self.policy["hiddenInformation"] == true
                })
                .skip(self.templates.field_offset)
                .take(16)
                .collect::<Vec<_>>()
                .chunks(4)
            {
                let row = self.row(content)?;
                for (index, field) in chunk {
                    self.template_button(
                        row,
                        ui_field_label(field),
                        if *index < 99 {
                            700 + index
                        } else {
                            1700 + index - 99
                        },
                        true,
                    )?;
                }
            }
        }
        if self.templates.picker {
            let row = self.row(content)?;
            self.template_button(row, "Önceki alanlar", 1773, true)?;
            self.template_button(row, "Sonraki alanlar", 1774, true)?;
        }
        Ok(())
    }
    fn draw_template_preview(&mut self, content: P) -> Result<()> {
        self.heading(content, "Önizleme ve sepete hazırlama")?;
        let preview = self.templates.preview.clone();
        self.draw_plan_items(content, &preview)?;
        let unfinished = self
            .templates
            .staging
            .as_ref()
            .is_some_and(|stage| stage.index < stage.items.len());
        let row = self.row(content)?;
        self.template_button(
            row,
            "Sepete al · oyundan tek tek incele",
            520,
            !preview.is_null() && !unfinished && !self.batch_active,
        )?;
        self.template_button(row, "Sepete git", 28, true)?;
        self.draw_plan_progress(content)?;
        self.paragraph(content,"Sepete ekleme oyuna yazmaz. Bilinen başlangıç değeri değişmişse inceleme durur; daha önce eklenen taslaklar korunur. Kaydet ve geri alma mevcut toplu kayıt ekranından yapılır.")
    }
    fn draw_plan_items(&mut self, content: P, preview: &Value) -> Result<()> {
        for item in preview["items"].as_array().into_iter().flatten().take(16) {
            self.paragraph(
                content,
                &format!(
                    "{} · {} · {} → {} · {} · {}",
                    item["playerName"].as_str().unwrap_or("Oyuncu"),
                    ui_field_label(item["field"].as_str().unwrap_or("")),
                    if item["before"].is_null() {
                        "Başlangıç gözlenmedi".into()
                    } else {
                        display_edit_scalar(
                            item["before"]["unit"].as_str().unwrap_or(""),
                            &item["before"]["value"],
                        )
                    },
                    display_edit_scalar(
                        item["after"]["unit"].as_str().unwrap_or(""),
                        &item["after"]["value"]
                    ),
                    crate::workspace::unit_label(item["after"]["unit"].as_str().unwrap_or("")),
                    match item["observation"].as_str() {
                        Some("unchanged") => "Gözlemde aynı",
                        Some("unobserved") => "Oyundan inceleme gerekli",
                        _ => "Değişiklik taslağı",
                    }
                ),
            )?;
        }
        for warning in preview["warnings"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .take(16)
        {
            self.paragraph(content, warning)?;
        }
        Ok(())
    }
    fn draw_plan_progress(&mut self, content: P) -> Result<()> {
        if let Some(stage) = self.templates.staging.as_ref() {
            let active = stage.active;
            let origin = if stage.origin == PlanOrigin::AiEdits {
                "AI editör taslağı"
            } else {
                "Şablon / CSV planı"
            };
            let status = format!(
                "İncelenen {} /{} · Sepete eklenen {} · Değişmeyen {}",
                stage.index, stage.total, stage.added, stage.unchanged
            );
            let message = stage.message.clone();
            let remaining = stage.index < stage.items.len();
            self.paragraph(content, &format!("İnceleme kaynağı: {origin}"))?;
            self.paragraph(content, &status)?;
            if let Some(message) = message {
                self.paragraph(content, &message)?;
            }
            let row = self.row(content)?;
            if active {
                self.template_button(row, "Kalan incelemeyi durdur", 519, true)?;
            } else if remaining {
                self.template_button(row, "Kalanları yeniden incele", 521, true)?;
                self.template_button(row, "Kalan incelemeyi bırak", 527, true)?;
            }
        }
        Ok(())
    }
    fn draw_ai_edit_review(&mut self, content: P) -> Result<()> {
        self.heading(content, "AI editör taslağı · yalnız önizleme")?;
        self.paragraph(content,"Bu taslak yalnız mevcut kadro içindir. Modelin önerisi oyuna yazılmaz. Önce alanları oyundan tek tek incele; uygun olanlar mevcut sepete eklenir. Gerçek değişiklikler için sepette ayrıca Kaydet gerekir.")?;
        if !self.ai_edit_review_current() {
            self.paragraph(content,"Güncel, incelenmiş bir AI editör taslağı yok. AI Asistan’da Editör taslağı iste türünü seç; yanıt tamamlanınca Son editör taslağını incele’ye bas.")?;
            self.template_button(content, "AI Asistan’a dön", 5, true)?;
            return self.draw_plan_progress(content);
        }
        let review = self.ai.edit_review.clone();
        self.paragraph(content, review["explanation"].as_str().unwrap_or(""))?;
        self.draw_plan_items(content, &review["plan"])?;
        let unfinished = self
            .templates
            .staging
            .as_ref()
            .is_some_and(|stage| stage.index < stage.items.len());
        let row = self.row(content)?;
        self.template_button(
            row,
            "Sepete hazırla · tek tek incele",
            1402,
            !unfinished && !self.batch_active,
        )?;
        self.template_button(row, "Sepete git", 28, true)?;
        self.template_button(row, "AI önizlemesini bırak", 1403, true)?;
        self.draw_plan_progress(content)?;
        self.paragraph(content,"Bilinen başlangıç değeri değişmişse inceleme durur. Sepete eklenenler ve diğer şablon taslakların korunur; gizli bilgi veya kariyer değişirse bu önizleme yeniden incelenmelidir.")
    }
    fn favourite_event(&mut self, event: usize, config: &Config) -> Result<()> {
        match event {
            58 => {
                let player = self.selected.ok_or("Önce bir oyuncu profili aç.")?;
                let revision = self.local_revision()?;
                let path = config.bridge.clone();
                self.begin(move || {
                    let list = guarded_read(
                        &path,
                        "favouritePlayers",
                        json!({"rosterRevision":revision}),
                    )?;
                    let selected = !list
                        .value
                        .as_array()
                        .into_iter()
                        .flatten()
                        .any(|row| row["playerId"] == player);
                    let data = guarded_read(
                        &path,
                        "setFavouritePlayer",
                        json!({"rosterRevision":revision,"playerId":player,"selected":selected}),
                    )?;
                    if list.policy != data.policy
                        || workspace_policy(&path)? != data.policy
                        || !observation_ready(
                            &crate::overlay::bridge(&path, "observationStatus", json!({}))?,
                            &json!(revision),
                        )
                    {
                        return Err(
                            "Favori işlemi sırasında çalışma alanı değişti. Listeyi yenile.".into(),
                        );
                    }
                    Ok(Response::Local {
                        view: LocalView::Favourites,
                        data,
                        revision,
                        player: Some(player),
                    })
                })?;
                self.receiver_kind = PendingKind::LocalWrite;
            }
            59 => {
                self.navigation_state.go(Screen::Favourites);
                self.local_read(
                    config,
                    LocalView::Favourites,
                    "favouritePlayers",
                    json!({}),
                    false,
                )?;
            }
            800 => {
                self.navigation_state.go(Screen::Filters);
                self.local_read(
                    config,
                    LocalView::Filters,
                    "savedPlayerFilters",
                    json!({}),
                    false,
                )?;
            }
            801 | 802 => {
                let mut params = json!({"name":self.local.fields.get("filterName").cloned().unwrap_or_default(),"query":self.search_query()?});
                if event == 802 {
                    params["id"] = json!(self
                        .local
                        .filter_selected
                        .as_deref()
                        .ok_or("Önce kayıtlı filtre seç.")?);
                }
                self.local_read(config, LocalView::Filters, "savePlayerFilter", params, true)?;
            }
            803 => {
                let id = self
                    .local
                    .filter_selected
                    .as_deref()
                    .ok_or("Önce bir filtre seç.")?
                    .to_owned();
                self.local_read(
                    config,
                    LocalView::Filters,
                    "deletePlayerFilter",
                    json!({"id":id}),
                    true,
                )?;
            }
            804 => {
                let filter = self
                    .local
                    .filters
                    .as_array()
                    .into_iter()
                    .flatten()
                    .find(|filter| filter["id"].as_str() == self.local.filter_selected.as_deref())
                    .cloned()
                    .ok_or("Önce kayıtlı bir filtre seç.")?;
                self.load_saved_query(filter["query"].clone());
                self.local.fields.insert(
                    "filterName".into(),
                    filter["name"].as_str().unwrap_or("").into(),
                );
                self.local.saved_running = filter["id"].as_str().map(str::to_owned);
                self.local.offset = 0;
                self.navigation_state.go(Screen::Scouting);
                self.run_saved_filter(config)?;
            }
            805 => self.local.filter_offset = self.local.filter_offset.saturating_sub(8),
            806 => {
                if self
                    .local
                    .filters
                    .as_array()
                    .is_some_and(|filters| self.local.filter_offset + 8 < filters.len())
                {
                    self.local.filter_offset += 8;
                }
            }
            807 => self.local.favourite_offset = self.local.favourite_offset.saturating_sub(25),
            808 => {
                if self
                    .local
                    .favourites
                    .as_array()
                    .is_some_and(|items| self.local.favourite_offset + 25 < items.len())
                {
                    self.local.favourite_offset += 25;
                }
            }
            820..=827 => {
                let filter = self
                    .local
                    .filters
                    .as_array()
                    .and_then(|items| items.get(self.local.filter_offset + event - 820))
                    .ok_or("Filtre listesi yenilendi.")?;
                self.local.filter_selected = filter["id"].as_str().map(str::to_owned);
            }
            1100..=1124 => {
                let item = self
                    .local
                    .favourites
                    .as_array()
                    .and_then(|items| items.get(self.local.favourite_offset + event - 1100))
                    .cloned()
                    .ok_or("Favori listesi yenilendi.")?;
                if item["available"] != true {
                    return Err("Bu favori güncel kadroda bulunmuyor.".into());
                }
                let roster = self.roster.as_ref().ok_or("Önce kadroyu yükle.")?;
                let id = item["playerId"]
                    .as_u64()
                    .ok_or("Favori oyuncu kimliği eksik.")?;
                let params = json!({"id":id,"capturedAt":roster.summary["capturedAt"],"rosterRevision":roster.summary["rosterRevision"]});
                self.selected = Some(id);
                self.detail = Value::Null;
                self.inspection = Value::Null;
                self.journal = Value::Null;
                self.inspection_field = None;
                self.navigation_state.go(Screen::Player);
                let path = config.bridge.clone();
                self.begin(move || {
                    let mut data = guarded_read(
                        &path,
                        "rosterPlayer",
                        crate::panel_roster::player_request(params)?,
                    )?;
                    data.value = crate::panel_roster::project(data.value, true)?;
                    Ok(Response::Detail(data))
                })?;
            }
            1125..=1149 => {
                let item = self
                    .local
                    .favourites
                    .as_array()
                    .and_then(|items| items.get(self.local.favourite_offset + event - 1125))
                    .ok_or("Favori listesi yenilendi.")?;
                self.local_read(
                    config,
                    LocalView::Favourites,
                    "setFavouritePlayer",
                    json!({"playerId":item["playerId"],"selected":false}),
                    true,
                )?;
            }
            _ => {}
        }
        Ok(())
    }
    fn load_saved_query(&mut self, query: Value) {
        self.local.quick_mode = false;
        for key in [
            "search",
            "minAge",
            "maxAge",
            "minCondition",
            "minForm",
            "minCa",
            "minPa",
            "minRoleScore",
        ] {
            self.local.fields.remove(key);
            if !query[key].is_null() {
                self.local.fields.insert(
                    key.into(),
                    query[key]
                        .as_str()
                        .map(str::to_owned)
                        .unwrap_or_else(|| query[key].to_string()),
                );
            }
        }
        self.local.trait_filter_open = query["preferredMoves"]
            .as_object()
            .is_some_and(|rules| !rules.is_empty());
        self.local.trait_filter_page = 0;
        self.local.query = query;
        self.local.search = Value::Null;
    }
    fn run_saved_filter(&mut self, config: &Config) -> Result<()> {
        let id = self
            .local
            .saved_running
            .clone()
            .ok_or("Çalıştırılacak kayıtlı filtre yok.")?;
        self.local.search = Value::Null;
        self.local_read(
            config,
            LocalView::Search,
            "runSavedPlayerFilter",
            json!({"id":id,"offset":self.local.offset}),
            false,
        )
    }
    fn draw_favourites(&mut self, content: P) -> Result<()> {
        self.paragraph(content,"Favoriler bu doğrulanmış kariyer çalışma alanına aittir. Oyun kadrosunu, transfer listesini veya oyuncu değerlerini değiştirmez.")?;
        self.command_button(content, "Favorileri yenile", 59)?;
        let items = self
            .local
            .favourites
            .as_array()
            .cloned()
            .unwrap_or_default();
        self.paragraph(content, &format!("{} /128 favori", items.len()))?;
        if items.is_empty() {
            return self.paragraph(
                content,
                "Oyuncu profilindeki Favori düğmesiyle ilk oyuncunu ekleyebilirsin.",
            );
        }
        for (index, item) in items
            .iter()
            .skip(self.local.favourite_offset)
            .take(25)
            .enumerate()
        {
            let row = self.row(content)?;
            let name = item["name"]
                .as_str()
                .unwrap_or("Güncel kadroda bulunmayan oyuncu");
            let open = self.command_button(row, name, 1100 + index)?;
            self.ui
                .enabled(&mut self.runtime, open, item["available"] == true)?;
            self.command_button(row, "Favoriden çıkar", 1125 + index)?;
        }
        let row = self.row(content)?;
        self.command_button(row, "Önceki favoriler", 807)?;
        self.command_button(row, "Sonraki favoriler", 808)?;
        Ok(())
    }
    fn draw_saved_filters(&mut self, content: P) -> Result<()> {
        self.paragraph(content,"Kayıtlı filtreler yalnız güncel kadroda arar. Gizli bilgiler gerektiren filtreler o tercih kapalıyken gösterilmez.")?;
        self.command_button(content, "Filtre listesini yenile", 800)?;
        let filters = self.local.filters.as_array().cloned().unwrap_or_default();
        self.paragraph(content, &format!("{} /32 görünür filtre", filters.len()))?;
        for (index, filter) in filters
            .iter()
            .skip(self.local.filter_offset)
            .take(8)
            .enumerate()
        {
            self.command_button(
                content,
                &format!(
                    "{}{}",
                    if filter["id"].as_str() == self.local.filter_selected.as_deref() {
                        "✓ "
                    } else {
                        ""
                    },
                    filter["name"].as_str().unwrap_or("Filtre")
                ),
                820 + index,
            )?;
        }
        let row = self.row(content)?;
        self.command_button(row, "Önceki filtreler", 805)?;
        self.command_button(row, "Sonraki filtreler", 806)?;
        if self.local.filter_selected.is_some() {
            let row = self.row(content)?;
            self.command_button(row, "Seçileni çalıştır ve aramada düzenle", 804)?;
            self.template_button(row, "Seçili filtreyi sil", 803, true)?;
        }
        self.heading(content, "Arama formundaki filtreyi kaydet")?;
        self.local_input(content, "filterName", "Filtre adı", 360.0)?;
        let row = self.row(content)?;
        self.template_button(row, "Yeni filtre olarak kaydet", 801, true)?;
        if self.local.filter_selected.is_some() {
            self.template_button(row, "Seçili filtreyi arama formuyla güncelle", 802, true)?;
        }
        self.command_button(content, "Arama formuna dön", 60)?;
        self.paragraph(content,"Kaydetme, Oyuncu ara ekranındaki mevcut filtre tercihlerini kullanır; sıralama ve özellik sınırları aynı Rust sorgusundan çalışır.")
    }
    fn local_revision(&self) -> Result<String> {
        if !self.context_verified || self.refresh_required {
            return Err("Önce güncel kadro görünümünü yükle.".into());
        }
        self.roster
            .as_ref()
            .and_then(|r| r.summary["rosterRevision"].as_str())
            .filter(|revision| valid_revision(revision))
            .map(str::to_owned)
            .ok_or("Önce Load Game ile kadroyu yükle.".into())
    }
    fn local_read(
        &mut self,
        config: &Config,
        view: LocalView,
        method: &'static str,
        mut params: Value,
        persistent: bool,
    ) -> Result<()> {
        let revision = self.local_revision()?;
        params["rosterRevision"] = json!(revision);
        if matches!(view, LocalView::Lists) {
            params["listId"] = json!(self.local.preferred_list.or(self.local.list));
            params["offset"] = json!(self.local.list_offset);
            params["playerId"] = json!(self.selected);
            self.local.list_page = Value::Null;
            self.local.list_membership = Value::Null;
        }
        let player = self.selected;
        let path = config.bridge.clone();
        self.begin(move || {
            let preview_file = if matches!(view, LocalView::ListFilePreview) {
                params["fileName"].as_str().map(str::to_owned)
            } else {
                None
            };
            let preview_input = if matches!(view, LocalView::ListImportPreview) {
                params["json"].as_str().map(str::to_owned)
            } else {
                None
            };
            let mut data = guarded_read(&path, method, params)?;
            if let LocalView::Finance { kind, offset, .. } = view {
                finance_page::validate_finance_view(
                    &data.value,
                    kind,
                    offset,
                    &revision,
                    &data.policy,
                )?;
            }
            if matches!(view, LocalView::Staff) {
                staff_page::validate_staff_view(&data.value, &revision, &data.policy)?;
            }
            if matches!(view, LocalView::Lists) {
                validate_list_workspace(&data.value, &revision)?;
            }
            if matches!(view, LocalView::ListChange)
                && (data.value["scope"] != "currentRoster"
                    || data.value["rosterRevision"] != revision
                    || data.value["reload"] != true)
            {
                return Err("Liste işlem onayı güncel çalışma alanına ait değil.".into());
            }
            if let Some(file) = preview_file {
                validate_list_file_preview(&data.value, &revision)?;
                if data.value["fileName"] != file {
                    return Err("Dosya önizlemesi seçilen dosyayla eşleşmiyor.".into());
                }
            }
            if matches!(view, LocalView::ListFiles) {
                let files = data.value["files"]
                    .as_array()
                    .filter(|rows| rows.len() <= 100)
                    .ok_or("Liste dosyaları doğrulanamadı.")?;
                if data.value["scope"] != "currentRoster"
                    || data.value["rosterRevision"] != revision
                    || data.value["location"] != "İndirilenler"
                    || data.value["maxBytes"] != 3 * 1024 * 1024
                    || data.value["truncated"].as_bool().is_none()
                    || files.iter().any(|file| {
                        file["fileName"]
                            .as_str()
                            .is_none_or(|name| !own_list_file_name(name))
                            || file["byteCount"]
                                .as_u64()
                                .is_none_or(|n| n > 3 * 1024 * 1024)
                    })
                {
                    return Err("Liste dosya kapsamı doğrulanamadı.".into());
                }
            }
            if let Some(input) = preview_input {
                validate_list_preview(&data.value, &revision)?;
                data.value = json!({"preview":data.value,"inputJson":input});
            }
            if method == "quickSearchPlayers" {
                validate_quick_query(
                    data.value["query"]
                        .as_str()
                        .ok_or("Hızlı arama yanıtı doğrulanamadı.")?,
                )?;
                if data.value["scope"] != "currentRoster"
                    || data.value["ratingsRevision"].as_u64() != data.ratings_revision
                {
                    return Err("Hızlı arama kapsamı veya analiz sürümü doğrulanamadı.".into());
                }
            }
            if matches!(view, LocalView::ExportOptions) {
                validate_export_options(&data.value)?;
            }
            if matches!(view, LocalView::Filters) {
                let selected = if method == "savePlayerFilter" {
                    data.value["id"].clone()
                } else {
                    Value::Null
                };
                if matches!(method, "savePlayerFilter" | "deletePlayerFilter") {
                    data = guarded_read(
                        &path,
                        "savedPlayerFilters",
                        json!({"rosterRevision":revision}),
                    )?;
                }
                data.value = json!({"items":data.value,"selectedId":selected});
            }
            if matches!(view, LocalView::QuickTools) {
                let help = guarded_read(&path, "quickSearchHelp", json!({}))?;
                if data.policy != help.policy {
                    return Err("Arama tercihleri okuma sırasında değişti. Yeniden oku.".into());
                }
                validate_quick_tools(
                    &data.value,
                    &help.value,
                    data.policy["hiddenInformation"] == true,
                )?;
                data.value = json!({"history":data.value,"help":help.value});
            }
            let observation = crate::overlay::bridge(&path, "observationStatus", json!({}))?;
            if !observation_ready(&observation, &json!(revision))
                || workspace_policy(&path)? != data.policy
            {
                return Err(
                    "Kadro veya bilgi tercihleri yenilendi. Sayfayı güncel verilerle yeniden oku."
                        .into(),
                );
            }
            Ok(Response::Local {
                view,
                data,
                revision,
                player,
            })
        })?;
        if persistent {
            self.receiver_kind = PendingKind::LocalWrite;
        }
        self.local.reload = false;
        Ok(())
    }
    fn search_query(&self) -> Result<Value> {
        let mut query = self.local.query.as_object().cloned().unwrap_or_default();
        for key in [
            "search",
            "minAge",
            "maxAge",
            "minCondition",
            "minForm",
            "minCa",
            "minPa",
            "minRoleScore",
        ] {
            query.remove(key);
            let Some(text) = self
                .local
                .fields
                .get(key)
                .map(|s| s.trim())
                .filter(|s| !s.is_empty())
            else {
                continue;
            };
            let value = if key == "search" {
                json!(text)
            } else if matches!(key, "minForm" | "minRoleScore") {
                let number = text
                    .replace(',', ".")
                    .parse::<f64>()
                    .ok()
                    .filter(|v| v.is_finite())
                    .ok_or("Filtre için geçerli bir sayı yaz.")?;
                json!(number)
            } else {
                json!(text
                    .parse::<u64>()
                    .map_err(|_| "Filtre için pozitif tam sayı yaz.")?)
            };
            query.insert(key.into(), value);
        }
        if self.policy["hiddenInformation"] != true {
            query.remove("minCa");
            query.remove("minPa");
            if let Some(moves) = query
                .get_mut("preferredMoves")
                .and_then(Value::as_object_mut)
            {
                moves.retain(|key, _| preferred_move_ui(key).is_none_or(|entry| !entry.hidden));
            }
        }
        query.insert("offset".into(), json!(self.local.offset));
        query.insert("limit".into(), json!(25));
        Ok(Value::Object(query))
    }
    fn search_local(&mut self, config: &Config) -> Result<()> {
        self.local.quick_mode = false;
        self.local.saved_running = None;
        let query = self.search_query()?;
        self.local.search = Value::Null;
        self.local_read(
            config,
            LocalView::Search,
            "scoutPlayers",
            json!({"query":query}),
            false,
        )
    }
    fn quick_search(&mut self, config: &Config, query: String) -> Result<()> {
        validate_quick_query(&query)?;
        self.local.quick_mode = true;
        self.local.saved_running = None;
        self.local.search = Value::Null;
        self.local_read(
            config,
            LocalView::Search,
            "quickSearchPlayers",
            json!({"query":query,"offset":self.local.offset,"limit":25}),
            false,
        )
    }
    fn quick_tools(&mut self, config: &Config, clear: bool) -> Result<()> {
        self.local.quick_tools_reload = false;
        self.local_read(
            config,
            LocalView::QuickTools,
            if clear {
                "clearQuickSearchHistory"
            } else {
                "quickSearchHistory"
            },
            json!({}),
            clear,
        )
    }
    fn quick_event(&mut self, event: usize, config: &Config) -> Result<()> {
        match event {
            930 => {
                self.local.quick_mode = false;
                self.local.search = Value::Null;
                self.local.offset = 0;
            }
            931 => {
                self.local.quick_mode = true;
                self.local.search = Value::Null;
                self.local.offset = 0;
                if self.local.quick_history.is_null()
                    || self.local.quick_help.is_null()
                    || self.local.quick_tools_reload
                {
                    self.quick_tools(config, false)?;
                }
            }
            932 => {
                self.local.offset = 0;
                self.quick_search(
                    config,
                    self.local
                        .fields
                        .get("quickQuery")
                        .cloned()
                        .unwrap_or_default(),
                )?;
            }
            933 => self.quick_tools(config, false)?,
            934 => self.quick_tools(config, true)?,
            935 => {
                self.local.quick_history_offset = self.local.quick_history_offset.saturating_sub(8)
            }
            936 => {
                if self.local.quick_history["entries"]
                    .as_array()
                    .is_some_and(|v| self.local.quick_history_offset + 8 < v.len())
                {
                    self.local.quick_history_offset += 8;
                }
            }
            940..=947 | 950..=957 => {
                let query = if event < 950 {
                    self.local.quick_history["entries"]
                        .as_array()
                        .and_then(|rows| rows.get(self.local.quick_history_offset + event - 940))
                        .and_then(|row| row["query"].as_str())
                } else {
                    self.local.quick_help["examples"]
                        .as_array()
                        .and_then(|rows| rows.get(event - 950))
                        .and_then(Value::as_str)
                }
                .ok_or("Arama örneği veya geçmişi yenilendi.")?
                .to_owned();
                validate_quick_query(&query)?;
                self.local.fields.insert("quickQuery".into(), query);
                self.local.offset = 0;
                self.local.search = Value::Null;
            }
            _ => {}
        }
        Ok(())
    }
    fn export_player_ids(&self) -> Result<Option<Vec<u64>>> {
        let ids = match self.local.export_target {
            0 => return Ok(None),
            1 => vec![self
                .selected
                .ok_or("Bu seçim için önce bir oyuncu profili aç.")?],
            2 => self.local.compare_ids.clone(),
            _ => return Err("Dışa aktarma oyuncu seçimi geçersiz.".into()),
        };
        let roster = self.roster.as_ref().ok_or("Önce güncel kadroyu yükle.")?;
        let mut seen = HashSet::new();
        if ids.is_empty()
            || ids.len() > 3
            || ids.iter().any(|id| {
                !seen.insert(*id)
                    || !roster
                        .players
                        .iter()
                        .any(|row| row["id"].as_u64() == Some(*id))
            })
        {
            return Err("Seçilen oyuncular güncel kadroda doğrulanamadı. Oyuncu veya karşılaştırma seçimini güncelle.".into());
        }
        Ok(Some(ids))
    }
    fn export_event(&mut self, event: usize, config: &Config) -> Result<()> {
        match event {
            960 => {
                let revision = self.local_revision()?;
                let scope = self.conversation["scope"]
                    .as_str()
                    .filter(|scope| !scope.is_empty() && scope.len() <= 512)
                    .ok_or("Önce güncel sohbet durumunu oku.")?
                    .to_owned();
                let path = config.bridge.clone();
                self.begin(move || {
                    let (value, host) = crate::overlay::bridge_bound(
                        &path,
                        "exportConversationJson",
                        json!({"rosterRevision":revision,"scope":scope}),
                    )?;
                    Ok(Response::ConversationExport { value, host })
                })?;
                self.receiver_kind = PendingKind::LocalWrite;
                self.message("Kayıtlı sohbet mesajları İndirilenler’e aktarılıyor; canlı yanıt metni alınmıyor.")?;
            }
            970 => {
                self.local.export_open = !self.local.export_open;
                if self.local.export_open && self.local.export_options.is_null() {
                    self.local.export_options_reload = false;
                    self.local_read(
                        config,
                        LocalView::ExportOptions,
                        "rosterExportOptions",
                        json!({}),
                        false,
                    )?;
                }
            }
            971 => {
                self.local.export_options_reload = false;
                self.local_read(
                    config,
                    LocalView::ExportOptions,
                    "rosterExportOptions",
                    json!({}),
                    false,
                )?;
            }
            972 => {
                self.local.export_column_offset = self.local.export_column_offset.saturating_sub(8)
            }
            973 => {
                if self.local.export_options["columns"]
                    .as_array()
                    .is_some_and(|rows| {
                        self.local.export_column_offset + 8
                            < rows
                                .iter()
                                .filter(|row| {
                                    row["private"] != true
                                        || self.policy["hiddenInformation"] == true
                                })
                                .count()
                    })
                {
                    self.local.export_column_offset += 8;
                }
            }
            974 => {
                self.local.export_columns = self.local.export_options["columns"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter(|column| column["private"] == false)
                    .filter_map(|column| column["key"].as_str().map(str::to_owned))
                    .collect();
                self.local.export_initialized = true;
            }
            975 => {
                self.local.export_columns.clear();
                self.local.export_initialized = true;
            }
            976 => self.local.export_target = (self.local.export_target + 1) % 3,
            977 => {
                let revision = self.local_revision()?;
                validate_export_options(&self.local.export_options)?;
                if self.local.export_columns.is_empty() || self.local.export_columns.len() > 143 {
                    return Err("CSV için en az bir alan seç.".into());
                }
                for key in &self.local.export_columns {
                    if !self.local.export_options["columns"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .any(|column| {
                            column["key"] == *key
                                && (column["private"] != true
                                    || self.policy["hiddenInformation"] == true)
                        })
                    {
                        return Err(
                            "CSV seçimi mevcut bilgi tercihine uygun değil; alanları yeniden seç."
                                .into(),
                        );
                    }
                }
                let mut params =
                    json!({"rosterRevision":revision,"columns":self.local.export_columns});
                if let Some(ids) = self.export_player_ids()? {
                    params["playerIds"] = json!(ids);
                }
                let path = config.bridge.clone();
                self.begin(move || {
                    let (value, host) =
                        crate::overlay::bridge_bound(&path, "exportRosterCsv", params)?;
                    Ok(Response::Export { value, host })
                })?;
                self.receiver_kind = PendingKind::LocalWrite;
                self.message("Seçilen oyuncu ve alanlar CSV’ye aktarılıyor. Yalnızca gözlenen değerler yazılacak.")?;
            }
            980..=987 => {
                let columns: Vec<_> = self.local.export_options["columns"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter(|column| {
                        column["private"] != true || self.policy["hiddenInformation"] == true
                    })
                    .collect();
                let key = columns
                    .get(self.local.export_column_offset + event - 980)
                    .and_then(|row| row["key"].as_str())
                    .ok_or("CSV alan listesi yenilendi.")?
                    .to_owned();
                if self.local.export_columns.contains(&key) {
                    self.local.export_columns.retain(|old| *old != key);
                } else {
                    self.local.export_columns.push(key);
                }
                self.local.export_initialized = true;
            }
            _ => {}
        }
        Ok(())
    }
    fn selected_list(&self) -> Option<&Value> {
        self.local
            .lists
            .as_array()?
            .iter()
            .find(|list| list["id"].as_i64() == self.local.list)
    }
    fn list_preview_current(&self) -> bool {
        let source = if self.local.list_preview_is_file {
            self.local.list_tab == 3
                && self.local.list_preview["maxBytes"] == 3 * 1024 * 1024
                && self.local.list_preview["maxEntries"] == 5000
                && digest_string(&self.local.list_preview["sha256"])
                && self.local.list_preview["fileName"].as_str()
                    == self.local.list_file_selected.as_deref()
        } else {
            self.local.list_tab == 2
                && self.local.list_preview["maxBytes"] == 7168
                && self.local.list_preview["maxEntries"] == 128
                && self.local.fields.get("listJson").map(String::as_str)
                    == Some(self.local.list_preview_input.as_str())
        };
        self.context_verified
            && !self.refresh_required
            && self.local.list_preview["scope"] == "currentRoster"
            && self.local.list_preview["requiresMatchedOnlyConfirmation"] == true
            && self.roster.as_ref().is_some_and(|roster| {
                roster.summary["rosterRevision"] == self.local.list_preview["rosterRevision"]
            })
            && source
    }
    fn read_list_file_preview(&mut self, config: &Config, offset: usize) -> Result<()> {
        let name = self
            .local
            .list_file_selected
            .clone()
            .ok_or("Önce İndirilenler’deki bir Asistan liste dosyasını seç.")?;
        self.local.list_matched_confirm = false;
        self.local_read(
            config,
            LocalView::ListFilePreview,
            "previewShortlistFile",
            json!({"fileName":name,"offset":offset}),
            false,
        )
    }
    fn list_file_event(&mut self, event: usize, config: &Config) -> Result<()> {
        self.local_revision()?;
        match event {
            1200..=1202 => self.local.list_tab = event - 1200,
            1203 | 1204 => {
                let id = self.local.list.ok_or("Önce bir liste seç.")?;
                let name = self
                    .local
                    .fields
                    .get("listManageName")
                    .cloned()
                    .unwrap_or_default();
                self.local_read(
                    config,
                    LocalView::ListChange,
                    "shortlistMutation",
                    json!({"action":if event==1203 {"rename"}else{"duplicate"},"listId":id,"name":name}),
                    true,
                )?;
            }
            1205 => {
                let text = self
                    .local
                    .fields
                    .get("listJson")
                    .cloned()
                    .unwrap_or_default();
                if text.len() > 7168 {
                    return Err("Liste JSON’u en fazla 7 KiB olabilir.".into());
                }
                self.local.list_preview = Value::Null;
                self.local.list_preview_input.clear();
                self.local.list_matched_confirm = false;
                self.local.list_import_offset = 0;
                self.local_read(
                    config,
                    LocalView::ListImportPreview,
                    "previewShortlistImport",
                    json!({"json":text}),
                    false,
                )?;
            }
            1206 => {
                if !self.list_preview_current() || self.local.list_preview["canImport"] != true {
                    return Err("Önce bu JSON için güncel eşleşmeleri önizle.".into());
                }
                self.local.list_matched_confirm = !self.local.list_matched_confirm;
            }
            1207 => {
                if !self.list_preview_current()
                    || !self.local.list_matched_confirm
                    || self.local.list_preview["canImport"] != true
                {
                    return Err(
                        "Yalnız tam eşleşen üyelerin alınacağını güncel önizlemede onayla.".into(),
                    );
                }
                let name = self
                    .local
                    .fields
                    .get("listImportName")
                    .cloned()
                    .unwrap_or_default();
                let params = if self.local.list_preview_is_file {
                    json!({"action":"fileImport","name":name,"fileName":self.local.list_preview["fileName"],"sha256":self.local.list_preview["sha256"],"matchedOnly":true})
                } else {
                    json!({"action":"pasteImport","name":name,"json":self.local.fields.get("listJson").cloned().ok_or("Liste JSON’u eksik.")?,"matchedOnly":true})
                };
                self.local_read(
                    config,
                    LocalView::ListChange,
                    "shortlistMutation",
                    params,
                    true,
                )?;
                self.local.list_matched_confirm = false;
            }
            1208 => {
                self.local.fields.remove("listJson");
                self.local.list_preview = Value::Null;
                self.local.list_preview_input.clear();
                self.local.list_matched_confirm = false;
            }
            1209 => {
                let revision = self.local_revision()?;
                let id = self.local.list.ok_or("Önce bir liste seç.")?;
                let path = config.bridge.clone();
                self.begin(move || {
                    let (value, host) = crate::overlay::bridge_bound(
                        &path,
                        "exportShortlistJson",
                        json!({"rosterRevision":revision,"listId":id}),
                    )?;
                    Ok(Response::ListExport { value, host })
                })?;
                self.receiver_kind = PendingKind::LocalWrite;
                self.message(
                    "Seçili Asistan listesi kendi JSON biçiminde İndirilenler’e aktarılıyor.",
                )?;
            }
            1210 => {
                if self.local.list_preview_is_file {
                    self.read_list_file_preview(
                        config,
                        self.local.list_import_offset.saturating_sub(25),
                    )?;
                } else {
                    self.local.list_import_offset =
                        self.local.list_import_offset.saturating_sub(12);
                }
            }
            1211 => {
                let step = if self.local.list_preview_is_file {
                    25
                } else {
                    12
                };
                if self.local.list_preview["total"]
                    .as_u64()
                    .is_some_and(|total| {
                        self.local.list_import_offset as u64 + (step as u64) < total
                    })
                {
                    let offset = self.local.list_import_offset + step;
                    if self.local.list_preview_is_file {
                        self.read_list_file_preview(config, offset)?;
                    } else {
                        self.local.list_import_offset = offset;
                    }
                }
            }
            1212 => {
                self.local.list_tab = 3;
                if self.local.list_files.is_null() {
                    self.local_read(
                        config,
                        LocalView::ListFiles,
                        "shortlistFiles",
                        json!({}),
                        false,
                    )?;
                }
            }
            1213 => self.read_list_file_preview(config, 0)?,
            1214 => self.local_read(
                config,
                LocalView::ListFiles,
                "shortlistFiles",
                json!({}),
                false,
            )?,
            1215 => self.local.list_file_offset = self.local.list_file_offset.saturating_sub(8),
            1216 => {
                if self.local.list_files["files"]
                    .as_array()
                    .is_some_and(|files| self.local.list_file_offset + 8 < files.len())
                {
                    self.local.list_file_offset += 8;
                }
            }
            1220..=1227 => {
                let name = self.local.list_files["files"]
                    .as_array()
                    .and_then(|files| files.get(self.local.list_file_offset + event - 1220))
                    .and_then(|file| file["fileName"].as_str())
                    .filter(|name| own_list_file_name(name))
                    .ok_or("Dosya listesi yenilendi.")?
                    .to_owned();
                self.local.list_file_selected = Some(name);
                self.local.list_preview = Value::Null;
                self.local.list_matched_confirm = false;
                self.local.list_import_offset = 0;
            }
            _ => {}
        }
        Ok(())
    }
    fn local_event(&mut self, event: usize, config: &Config) -> Result<()> {
        match event {
            60 => {
                self.navigation_state.go(Screen::Scouting);
                if self.local.quick_mode {
                    self.quick_tools(config, false)?;
                } else {
                    self.search_local(config)?;
                }
            }
            61 => {
                self.local.offset = 0;
                self.search_local(config)?;
            }
            62 => {
                self.local.query = json!({});
                self.local.fields.retain(|key, _| key == "staffSearch");
                self.local.offset = 0;
                self.search_local(config)?;
            }
            63 => {
                cycle_choice(
                    &mut self.local.query,
                    "position",
                    &[
                        "", "GK", "DC", "DL", "DR", "DM", "MC", "AML", "AMR", "AMC", "ST",
                    ],
                );
                self.local.search = Value::Null;
            }
            64 => {
                cycle_choice(
                    &mut self.local.query,
                    "foot",
                    &["", "left", "right", "both"],
                );
                self.local.search = Value::Null;
            }
            65 => {
                let roles: Vec<_> = self.dashboard["roles"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|r| r["id"].as_str())
                    .collect();
                let mut choices = vec![""];
                choices.extend(roles);
                cycle_choice(&mut self.local.query, "roleId", &choices);
                self.local.search = Value::Null;
            }
            66 => {
                cycle_choice(
                    &mut self.local.query,
                    "sort",
                    if self.policy["hiddenInformation"] == true {
                        &[
                            "name",
                            "age",
                            "condition",
                            "form",
                            "role",
                            "ability",
                            "potential",
                        ]
                    } else {
                        &["name", "age", "condition", "form", "role"]
                    },
                );
                self.local.search = Value::Null;
            }
            67 | 68 => {
                let key = if event == 67 {
                    "descending"
                } else {
                    "availableOnly"
                };
                if !self.local.query.is_object() {
                    self.local.query = json!({});
                }
                self.local.query[key] = json!(self.local.query[key] != true);
                self.local.search = Value::Null;
            }
            69 => self.local.attribute = self.local.attribute.wrapping_add(1),
            92 => {
                self.local.attribute =
                    self.local
                        .attribute
                        .wrapping_add(if self.local.hidden_attribute {
                            HIDDEN_ATTRIBUTES.len() - 1
                        } else {
                            ATTRIBUTES.len() - 1
                        })
            }
            70 => {
                self.local.hidden_attribute =
                    self.policy["hiddenInformation"] == true && !self.local.hidden_attribute;
                self.local.attribute = 0;
            }
            71 => {
                let mut rule =
                    json!({"key":self.local.attribute_key(),"hidden":self.local.hidden_attribute});
                let mut has_bound = false;
                for (input, key) in [("attributeMin", "min"), ("attributeMax", "max")] {
                    if let Some(text) = self
                        .local
                        .fields
                        .get(input)
                        .map(|s| s.trim())
                        .filter(|s| !s.is_empty())
                    {
                        let value = text
                            .parse::<u8>()
                            .ok()
                            .filter(|v| (1..=20).contains(v))
                            .ok_or("Özellik sınırları 1–20 olmalı.")?;
                        rule[key] = json!(value);
                        has_bound = true;
                    }
                }
                if !has_bound {
                    return Err("En az bir özellik sınırı yaz.".into());
                }
                if !self.local.query.is_object() {
                    self.local.query = json!({});
                }
                if !self.local.query["attributes"].is_array() {
                    self.local.query["attributes"] = json!([]);
                }
                let rules = self.local.query["attributes"]
                    .as_array_mut()
                    .ok_or("Özellik filtresi hazırlanamadı.")?;
                if rules.len() >= 32 {
                    return Err("En fazla 32 özellik filtresi olabilir.".into());
                }
                rules.retain(|r| r["key"] != rule["key"] || r["hidden"] != rule["hidden"]);
                rules.push(rule);
                self.local.search = Value::Null;
            }
            72 => {
                self.local.query["attributes"] = json!([]);
                self.local.search = Value::Null;
            }
            73 => {
                self.navigation_state.go(Screen::Shortlists);
                self.local_read(
                    config,
                    LocalView::Lists,
                    "shortlistWorkspace",
                    json!({}),
                    false,
                )?;
            }
            74 => {
                let id = self.selected.ok_or("Önce bir oyuncu profili aç.")?;
                if self.local.compare_ids.contains(&id) {
                    self.local.compare_ids.retain(|other| *other != id);
                } else if self.local.compare_ids.len() < 3 {
                    self.local.compare_ids.push(id);
                } else {
                    return Err("Karşılaştırma için en fazla üç oyuncu seçebilirsin.".into());
                }
                self.local.comparison = Value::Null;
            }
            75 | 87 => {
                self.navigation_state.go(Screen::Comparison);
                if self.local.compare_ids.len() >= 2 {
                    self.local_read(
                        config,
                        LocalView::Comparison,
                        "comparePlayers",
                        json!({"ids":self.local.compare_ids}),
                        false,
                    )?;
                }
            }
            76 => {
                self.local.compare_ids.clear();
                self.local.comparison = Value::Null;
            }
            77 => {
                let id = self.selected.ok_or("Önce bir oyuncu profili aç.")?;
                self.navigation_state.go(Screen::Development);
                self.local_read(
                    config,
                    LocalView::Development,
                    "playerHistory",
                    json!({"playerId":id}),
                    false,
                )?;
            }
            78 => {
                self.local.history_attribute = (self.local.history_attribute + 1) % ATTRIBUTES.len()
            }
            79 => {
                let revision = self.local_revision()?;
                let path = config.bridge.clone();
                self.local.export_notice = None;
                self.begin(move || {
                    let (value, host) = crate::overlay::bridge_bound(
                        &path,
                        "exportRosterCsv",
                        json!({"rosterRevision":revision}),
                    )?;
                    Ok(Response::Export { value, host })
                })?;
                self.receiver_kind = PendingKind::LocalWrite;
                self.message("Güncel kadro İndirilenler’e aktarılıyor…")?;
            }
            80 => {
                let name = self
                    .local
                    .fields
                    .get("listName")
                    .cloned()
                    .unwrap_or_default();
                self.local_read(
                    config,
                    LocalView::ListChange,
                    "shortlistMutation",
                    json!({"action":"create","name":name}),
                    true,
                )?;
            }
            81 | 93 => {
                let ids: Vec<_> = self
                    .local
                    .lists
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|l| l["id"].as_i64())
                    .collect();
                if !ids.is_empty() {
                    let index = ids
                        .iter()
                        .position(|id| Some(*id) == self.local.list)
                        .unwrap_or(0);
                    let next = if event == 81 {
                        (index + 1) % ids.len()
                    } else {
                        (index + ids.len() - 1) % ids.len()
                    };
                    self.local.list = Some(ids[next]);
                    self.local.list_offset = 0;
                    self.local.search = Value::Null;
                    self.local_read(
                        config,
                        LocalView::Lists,
                        "shortlistWorkspace",
                        json!({}),
                        false,
                    )?;
                }
            }
            82 => {
                let id = self.local.list.ok_or("Önce bir liste seç veya oluştur.")?;
                self.local.query = json!({"listId":id});
                self.local
                    .fields
                    .retain(|key, _| matches!(key.as_str(), "listName" | "staffSearch"));
                self.local.offset = 0;
                self.navigation_state.go(Screen::Scouting);
                self.search_local(config)?;
            }
            83 => {
                let list = self
                    .selected_list()
                    .ok_or("Önce bir liste seç veya oluştur.")?;
                let player = self.selected.ok_or("Önce bir oyuncu profili aç.")?;
                if self.local.list_membership["playerId"].as_u64() != Some(player) {
                    return Err("Liste üyeliğini güncel oyuncuyla yeniden oku.".into());
                }
                let selected = self.local.list_membership["listed"] != true;
                self.local_read(
                    config,
                    LocalView::ListChange,
                    "shortlistMutation",
                    json!({"action":"setMember","listId":list["id"],"playerId":player,"selected":selected}),
                    true,
                )?;
            }
            84 => {
                let list = self.selected_list().ok_or("Önce bir liste seç.")?;
                if list["total"].as_u64() != Some(0) {
                    return Err("Yalnız boş listeler silinebilir.".into());
                }
                self.local_read(
                    config,
                    LocalView::ListChange,
                    "shortlistMutation",
                    json!({"action":"deleteEmpty","listId":list["id"]}),
                    true,
                )?;
            }
            85 => {
                if self.local.search["total"]
                    .as_u64()
                    .is_some_and(|total| self.local.offset as u64 + 25 < total)
                {
                    self.local.offset += 25;
                    if self.local.quick_mode {
                        self.quick_search(
                            config,
                            self.local
                                .quick_running
                                .clone()
                                .ok_or("Önce hızlı aramayı çalıştır.")?,
                        )?;
                    } else if self.local.saved_running.is_some() {
                        self.run_saved_filter(config)?;
                    } else {
                        self.search_local(config)?;
                    }
                }
            }
            86 => {
                self.local.offset = self.local.offset.saturating_sub(25);
                if self.local.quick_mode {
                    self.quick_search(
                        config,
                        self.local
                            .quick_running
                            .clone()
                            .ok_or("Önce hızlı aramayı çalıştır.")?,
                    )?;
                } else if self.local.saved_running.is_some() {
                    self.run_saved_filter(config)?;
                } else {
                    self.search_local(config)?;
                }
            }
            88..=90 => {
                let index = event - 88;
                if index < self.local.compare_ids.len() {
                    self.local.compare_ids.remove(index);
                    self.local.comparison = Value::Null;
                }
            }
            91 => {
                if self.local.query["listId"].is_null() {
                    self.local.query["listId"] = json!(self
                        .local
                        .list
                        .ok_or("Önce Listelerim’den bir liste seç.")?);
                } else {
                    self.local
                        .query
                        .as_object_mut()
                        .ok_or("Arama tercihi hazırlanamadı.")?
                        .remove("listId");
                }
                self.local.search = Value::Null;
            }
            94 => {
                self.local.reload = true;
            }
            95 => {
                let total = self
                    .selected_list()
                    .and_then(|list| list["total"].as_u64())
                    .unwrap_or(0) as usize;
                if self.local.list_offset + 25 < total {
                    self.local.list_offset += 25;
                    self.local_read(
                        config,
                        LocalView::Lists,
                        "shortlistWorkspace",
                        json!({}),
                        false,
                    )?;
                }
            }
            96 => {
                self.local.list_offset = self.local.list_offset.saturating_sub(25);
                self.local_read(
                    config,
                    LocalView::Lists,
                    "shortlistWorkspace",
                    json!({}),
                    false,
                )?;
            }
            _ => {}
        }
        Ok(())
    }
    fn handle_event(&mut self, event: usize, config: &Config) -> Result<()> {
        if event == 1208 && self.navigation_state.current == Screen::Shortlists {
            if let Some(input) = self.local.inputs.get("listJson").copied() {
                self.set_input(input, "")?;
            }
        }
        self.save_drafts()?;
        self.staff.input = None;
        self.local.inputs.clear();
        self.ratings.inputs.clear();
        match event {
            2600 => self.navigation_state.go(Screen::Tools),
            2601..=2603 => {
                if self.ai.action_receiver.is_some()
                    || self.ai.pending.is_some()
                    || self.conversation["busy"] == true
                {
                    return Err(
                        "İstek türünü değiştirmeden önce mevcut yanıtı tamamla veya durdur.".into(),
                    );
                }
                let purpose = match event {
                    2601 => AiPurpose::Chat,
                    2602 => AiPurpose::Tactics,
                    _ => AiPurpose::Edits,
                };
                if purpose == AiPurpose::Edits && self.policy["editorEnabled"] != true {
                    return Err("Editör taslağı için önce Editörü aç.".into());
                }
                self.ai.purpose = purpose;
            }
            2604 => self.ai.options_open = !self.ai.options_open,
            2500..=2506 => self.finance_event(event, config)?,
            2300..=2305 | 2320..=2345 | 2400..=2424 | 2430..=2439 => {
                self.staff_event(event, config)?
            }
            1900..=1903 | 2000..=2182 => self.trait_filter_event(event)?,
            1700..=1760 | 1773..=1774 | 1872..=1873 => self.template_event(event, config)?,
            1770..=1772 | 1800..=1860 | 1870..=1871 => self.preferred_move_event(event, config)?,
            1600..=1607 | 1610..=1619 => return self.normal_tactic_event(event, config),
            1620..=1625 => return self.tactic_file_event(event, config),
            1500..=1511 | 1513..=1514 | 1520..=1535 | 1540..=1549 => {
                return self.report_event(event, config);
            }
            1300..=1306 => return self.appearance_event(event, config),
            1200..=1216 | 1220..=1227 => self.list_file_event(event, config)?,
            960 | 970..=977 | 980..=987 => self.export_event(event, config)?,
            930..=936 | 940..=947 | 950..=957 => self.quick_event(event, config)?,
            900..=911 | 920..=927 => self.rating_event(event, config)?,
            58 | 59 | 800..=808 | 820..=827 | 1100..=1149 => self.favourite_event(event, config)?,
            500..=527 | 530..=535 | 600..=657 | 660..=675 | 700..=798 => {
                self.template_event(event, config)?
            }
            180..=188 | 197 | 300..=315 | 400..=415 | 450..=465 => {
                self.tactic_event(event, config)?
            }
            60..=96 => self.local_event(event, config)?,
            97 => self.copy_selected_player(CopyPlayerValue::Name)?,
            98 => self.copy_selected_player(CopyPlayerValue::Id)?,
            19 => self.navigation_state.go(Screen::Help),
            1 => self.navigation_state.home(),
            2 => self.navigation_state.go(Screen::Squad),
            3 => self.navigation_state.go(Screen::Club),
            4 => self.navigation_state.go(Screen::Analysis),
            5 => {
                let was_chat = self.navigation_state.current == Screen::Chat;
                self.navigation_state.go(Screen::Chat);
                self.ai.failures = 0;
                self.begin_ai_poll(config)?;
                if was_chat {
                    return self.refresh_chat_widgets();
                }
            }
            11 | 33..=39 | 56 | 57 | 1400..=1403 => return self.ai_event(event, config),
            6 => self.navigation_state.go(Screen::Settings),
            7 => {
                if !self.finance_back() {
                    self.navigation_state.back();
                }
            }
            8 | 9 => {
                if self.policy.is_null() {
                    return Err("Önce Load Game ile kulübünü yükle.".into());
                }
                let editor = if event == 8 {
                    self.policy["editorEnabled"] != true
                } else {
                    self.policy["editorEnabled"] == true
                };
                let hidden = editor
                    && if event == 9 {
                        self.policy["hiddenInformation"] != true
                    } else {
                        self.policy["hiddenInformation"] == true
                    };
                let params = json!({"scope":self.policy["scope"],"revision":self.policy["revision"],"editorEnabled":editor,"hiddenInformation":hidden});
                let path = config.bridge.clone();
                let selection = self.workspace_selection();
                self.begin_mutation(move || {
                    crate::overlay::bridge(&path, "setWorkspacePolicy", params)?;
                    Ok(workspace_response(
                        &path,
                        WorkspacePurpose::Projection,
                        selection,
                    ))
                })?;
                // Discard all private projections immediately, including old
                // conversations. The worker can only install a consistent view.
                self.discard_projection();
                self.policy = Value::Null;
                self.batch = Value::Null;
                if !hidden {
                    self.drafts.retain(|draft| {
                        !private_edit(draft.request["field"].as_str().unwrap_or(""))
                    });
                }
                self.message("Bilgi ve editör tercihleri güncelleniyor…")?;
            }
            10 => return self.send_ai(config),
            12 => {
                if self
                    .roster
                    .as_ref()
                    .is_some_and(|r| self.offset + 25 < r.players.len())
                {
                    self.offset += 25;
                }
            }
            13 => self.offset = self.offset.saturating_sub(25),
            14 => self.navigation_state.go(Screen::Editor),
            15 => {
                let params = self.current_edit_params()?;
                let path = config.bridge.clone();
                self.begin_mutation(move || {
                    let (value, host) = crate::overlay::bridge_bound(&path, "gameEdits", params)?;
                    Ok(Response::Edit { value, host })
                })?;
                self.inspection = Value::Null;
                self.edit_input = None;
                self.edit_draft = None;
                self.last_operation = None;
                self.last_receipt = Value::Null;
                self.discard_projection();
                self.refresh_projection = false;
                self.completion_notice = None;
                self.completion_batch_counts = None;
                self.message(
                    "Değişiklik oyuna gönderildi. Sonuç doğrulanıyor; tekrar gönderilmeyecek.",
                )?;
            }
            16 => {
                if self.pending_tactic.is_some() || self.pending_staff.is_some() {
                    return Err("Önce devam eden işlemin durumunu doğrula.".into());
                }
                if !self.undo_available() {
                    return Err(
                        "Son işlem bu oyuncu ve kadroyla eşleşmiyor. Geçmişi kontrol et.".into(),
                    );
                }
                let operation = self
                    .last_operation
                    .as_ref()
                    .ok_or("Geri alınacak son işlem bulunamadı.")?
                    .operation
                    .clone();
                let path = config.bridge.clone();
                self.begin_mutation(move || {
                    let (value, host) = crate::overlay::bridge_bound(
                        &path,
                        "gameEdits",
                        json!({"action":"undo","operationId":operation}),
                    )?;
                    Ok(Response::Edit { value, host })
                })?;
                self.last_operation = None;
                self.discard_projection();
                self.refresh_projection = false;
                self.completion_notice = None;
            }
            17 => {
                self.navigation_state.go(Screen::History);
                let uid = self
                    .selected
                    .or_else(|| self.roster.as_ref()?.players.first()?["id"].as_u64())
                    .ok_or("Önce bir oyuncu seç.")?;
                self.selected = Some(uid);
                let path = config.bridge.clone();
                self.begin(move || {
                    Ok(Response::Journal(guarded_read(
                        &path,
                        "gameEdits",
                        json!({"action":"journal","playerId":uid}),
                    )?))
                })?;
            }
            18 => {
                if self.pending_tactic.is_some() || self.pending_staff.is_some() {
                    return Err(
                        "Görünümü yenilemeden önce devam eden işlemin durumunu doğrula.".into(),
                    );
                }
                if self.batch_active {
                    return Err("Önce devam eden toplu işlemin sonucunu bekle.".into());
                }
                let purpose = WorkspacePurpose::Retry {
                    policy: self.policy_authority.clone(),
                };
                let selection = self.workspace_selection();
                self.discard_projection();
                self.refresh_projection = false;
                self.message(
                    "Güncel kadro yeniden okunuyor. Önceki değişiklik tekrar gönderilmeyecek.",
                )?;
                let path = config.bridge.clone();
                self.begin(move || Ok(workspace_response(&path, purpose, selection)))?;
                self.receiver_kind = PendingKind::Capture;
            }
            27 => {
                let params = self.current_edit_params()?;
                let request = params["request"].clone();
                if !self.drafts.is_empty()
                    && !same_workspace(&self.draft_policy, &self.policy_authority)
                {
                    return Err(
                        "Taslaklar başka bir kariyere ait. Taslakları temizleyip yeniden hazırla."
                            .into(),
                    );
                }
                let field = request["field"].as_str().ok_or("Taslak alanı eksik.")?;
                if private_edit(field) && self.policy["hiddenInformation"] != true {
                    return Err("Bu taslak için Gizli bilgiler açık olmalı.".into());
                }
                let target = if request["context"]["clubId"].is_null() {
                    request["context"]["playerUid"].clone()
                } else {
                    request["context"]["clubId"].clone()
                };
                let existing = self.drafts.iter().position(|draft| {
                    let other = if draft.request["context"]["clubId"].is_null() {
                        &draft.request["context"]["playerUid"]
                    } else {
                        &draft.request["context"]["clubId"]
                    };
                    draft.request["field"] == field && *other == target
                });
                let name = if request["context"]["clubId"].is_null() {
                    self.inspection["playerName"].as_str().unwrap_or("Oyuncu")
                } else {
                    self.roster
                        .as_ref()
                        .and_then(|r| r.summary["club"].as_str())
                        .unwrap_or("Kulüp")
                }
                .to_owned();
                let draft = CartDraft { name, request };
                if let Some(index) = existing {
                    self.drafts[index] = draft;
                } else if self.drafts.len() < 16 {
                    self.drafts.push(draft);
                } else {
                    return Err("Bir toplu kayıtta en fazla 16 değişiklik olabilir.".into());
                }
                self.draft_policy = self.policy_authority.clone();
                self.inspection = Value::Null;
                self.edit_input = None;
                self.edit_draft = None;
                self.message("Taslağa eklendi. Henüz oyunda değişiklik yapılmadı; Taslaklar ekranından birlikte kaydedebilirsin.")?;
            }
            28 => self.navigation_state.go(Screen::Drafts),
            29 => {
                if self.batch_active
                    || self.drafts.is_empty()
                    || self.policy["editorEnabled"] != true
                    || !self.context_verified
                    || self.refresh_required
                    || self.roster.is_none()
                {
                    return Err(
                        "Toplu kayıt için güncel kadro, açık Editör ve hazır taslaklar gerekli."
                            .into(),
                    );
                }
                if !same_workspace(&self.draft_policy, &self.policy_authority) {
                    return Err("Taslaklar bu çalışma alanına ait değil.".into());
                }
                let mut random = [0u8; 16];
                getrandom::fill(&mut random).map_err(|_| "Toplu işlem kimliği hazırlanamadı.")?;
                let id: String = random.iter().map(|byte| format!("{byte:02x}")).collect();
                let params = json!({"batchId":id,"requests":self.drafts.iter().map(|draft| draft.request.clone()).collect::<Vec<_>>()});
                if serde_json::to_vec(&params)
                    .map_err(|_| "Taslaklar hazırlanamadı.")?
                    .len()
                    > 12 * 1024
                {
                    return Err(
                        "Taslaklar bağlantı sınırını aşıyor. Daha az değişiklikle kaydet.".into(),
                    );
                }
                self.begin_batch_call(config, "editBatchStart", params, true)?;
                self.batch_id = Some(id);
                self.batch_policy = self.policy_authority.clone();
                self.batch_active = true;
                self.batch_failures = 0;
                self.batch = Value::Null;
                self.batch_labels = self.drafts.iter().map(|draft| draft.name.clone()).collect();
                self.drafts.clear();
                self.discard_projection();
                self.refresh_projection = false;
                self.completion_notice = None;
                self.last_operation = None;
                self.navigation_state.go(Screen::Drafts);
                self.message("Toplu kayıt başlatıldı. Her adım ayrı doğrulanacak; başlangıç isteği tekrar gönderilmeyecek.")?;
            }
            30 | 31 => {
                let id = self
                    .batch_id
                    .as_ref()
                    .filter(|id| valid_batch_id(id))
                    .ok_or("İzlenecek toplu işlem bulunamadı.")?
                    .clone();
                self.batch_failures = 0;
                self.begin_batch_call(
                    config,
                    if event == 31 {
                        "editBatchCancel"
                    } else {
                        "editBatchStatus"
                    },
                    json!({"batchId":id}),
                    event == 31,
                )?;
            }
            32 => {
                if !self.batch_active {
                    self.drafts.clear();
                    self.draft_policy = Value::Null;
                }
            }
            40..=55 => {
                if !self.batch_active && event - 40 < self.drafts.len() {
                    self.drafts.remove(event - 40);
                }
            }
            198 => self.attribute_picker = !self.attribute_picker,
            269 => self.position_picker = !self.position_picker,
            270..=283 => self.inspect_field(POSITION_EDIT_FIELDS[event - 270], config)?,
            284..=286 => self.inspect_field(REPUTATION_EDIT_FIELDS[event - 284], config)?,
            288..=289 => self.inspect_field(HEALTH_PERSONAL_EDIT_FIELDS[event - 288], config)?,
            290..=296 => self.inspect_field(CLUB_PROFILE_EDIT_FIELDS[event - 290], config)?,
            297..=298 => self.inspect_field(CONTRACT_EDIT_FIELDS[event - 297], config)?,
            299 => self.inspect_field(SHARPNESS_EDIT_FIELD, config)?,
            263 => self.inspect_field(MORALE_EDIT_FIELD, config)?,
            287 => {
                if self.policy["hiddenInformation"] != true {
                    return Err("Ham itibar için Gizli bilgiler açık olmalı.".into());
                }
                self.reputation_picker = !self.reputation_picker;
            }

            200..=261 => self.inspect_field(EDIT_ATTRIBUTES[event - 200], config)?,
            20..=26 => self.inspect_field(
                [
                    "conditionPercent",
                    "currentAbility",
                    "potentialAbility",
                    "keepHistoryAfterRetirement",
                    "clubBalance",
                    "clubTransferBudget",
                    "clubWeeklyWageBudget",
                ][event - 20],
                config,
            )?,
            100..=124 if self.navigation_state.current == Screen::Shortlists => {
                let list = self.selected_list().ok_or("Liste görünümü yenilendi.")?;
                let entry = self.local.list_page["entries"]
                    .as_array()
                    .and_then(|entries| entries.get(event - 100))
                    .ok_or("Liste görünümü yenilendi.")?;
                self.local_read(
                    config,
                    LocalView::ListChange,
                    "shortlistMutation",
                    json!({"action":"setMember","listId":list["id"],"playerId":entry["playerId"],"selected":false}),
                    true,
                )?;
            }
            100..=124 => {
                let roster = self
                    .roster
                    .as_ref()
                    .ok_or("Önce Load Game ile kadroyu yükle.")?;
                let player = if self.navigation_state.current == Screen::Scouting {
                    self.local.search["players"]
                        .as_array()
                        .and_then(|players| players.get(event - 100))
                } else {
                    let offset = if self.navigation_state.current == Screen::Home {
                        0
                    } else {
                        self.offset
                    };
                    roster.players.get(offset + event - 100)
                }
                .ok_or("Oyuncu sayfası yenilendi.")?;
                self.selected = player["id"].as_u64();
                self.inspection_field = None;
                let params = json!({"id":player["id"],"capturedAt":roster.summary["capturedAt"],"rosterRevision":roster.summary["rosterRevision"]});
                self.navigation_state.go(Screen::Player);
                self.detail = Value::Null;
                self.inspection = Value::Null;
                self.journal = Value::Null;
                let path = config.bridge.clone();
                self.begin(move || {
                    let mut detail = guarded_read(
                        &path,
                        "rosterPlayer",
                        crate::panel_roster::player_request(params)?,
                    )?;
                    detail.value = crate::panel_roster::project(detail.value, true)?;
                    Ok(Response::Detail(detail))
                })?;
            }
            _ => return Ok(()),
        }
        self.render_screen()
    }
    fn save_drafts(&mut self) -> Result<()> {
        self.staff_save_draft()?;
        if let Some(handle) = self.reports.input {
            let name = self.input_text(handle)?;
            if let Some(draft) = self.reports.draft.as_mut() {
                draft.name = name;
            }
        }
        self.save_ai_scroll()?;
        let rating_inputs: Vec<_> = self
            .ratings
            .inputs
            .iter()
            .map(|(key, handle)| (key.clone(), *handle))
            .collect();
        for (key, handle) in rating_inputs {
            let text = self.input_text(handle)?;
            if key == "conditionPenalty" {
                if let Some((_, value)) = self.ratings.penalty.as_mut() {
                    *value = text;
                }
            } else if let Some(draft) = self
                .ratings
                .selected
                .as_ref()
                .and_then(|id| self.ratings.drafts.get_mut(id))
            {
                draft.weights.insert(key, text);
            }
        }
        let template_inputs: Vec<_> = self
            .templates
            .inputs
            .iter()
            .map(|(key, handle)| (key.clone(), *handle))
            .collect();
        for (key, handle) in template_inputs {
            let text = self.input_text(handle)?;
            self.templates.form.insert(key, text);
        }
        if let Some(input) = self.templates.csv_input {
            self.templates.csv = self.input_text_limit(input, 12288, 12288)?;
        }
        if let Some(input) = self.tactics.input {
            let text = self.input_text(input)?;
            if text != self.tactics.explanation {
                self.tactics.review = Value::Null;
                self.tactics.normal_preview = Value::Null;
                self.tactics.normal_policy = Value::Null;
            }
            self.tactics.explanation = text;
        }
        let inputs: Vec<_> = self
            .local
            .inputs
            .iter()
            .map(|(key, handle)| (key.clone(), *handle))
            .collect();
        for (key, handle) in inputs {
            let text = if key == "quickQuery" {
                self.input_text_limit(handle, 512, 512)?
            } else if key == "listJson" {
                self.input_text_limit(handle, 7168, 7168)?
            } else {
                self.input_text(handle)?
            };
            if key == "listJson" && self.local.fields.get(&key) != Some(&text) {
                self.local.list_preview = Value::Null;
                self.local.list_matched_confirm = false;
            }
            self.local.fields.insert(key, text);
        }
        if let Some(input) = self.chat_input {
            self.chat_draft = self.input_text(input)?;
        }
        if let Some(input) = self.edit_input {
            self.edit_draft = Some((self.edit_input_key.clone(), self.input_text(input)?));
        }
        Ok(())
    }
    fn set_input(&mut self, handle: usize, text: &str) -> Result<()> {
        let input = self.runtime.object(handle)?;
        let class = self
            .ui
            .class(&self.runtime, UI_IMAGE, "UnityEngine.UIElements.TextField")?;
        let set = self.ui.method(
            &mut self.runtime,
            class,
            "set_value",
            &["System.String"],
            "System.Void",
            false,
        )?;
        let text = self.runtime.new_string(text)?;
        self.runtime.invoke(set, input, &mut [text])?;
        Ok(())
    }
    fn render_screen(&mut self) -> Result<()> {
        self.save_drafts()?;
        self.clear_rows()?;
        self.chat_input = None;
        self.edit_input = None;
        self.staff.input = None;
        self.local.inputs.clear();
        self.tactics.input = None;
        self.templates.inputs.clear();
        self.templates.csv_input = None;
        self.ratings.inputs.clear();
        let Some(handle) = self.rows else {
            return Ok(());
        };
        let content = self.runtime.object(handle)?;
        let start = self.handles.len();
        self.refresh_chrome()?;
        let result = self.draw_screen(content);
        self.row_handles.extend(self.handles.drain(start..));
        result
    }
    fn rating_call(
        &mut self,
        config: &Config,
        method: &'static str,
        params: Value,
        action: RatingAction,
    ) -> Result<()> {
        let write = !matches!(action, RatingAction::Read);
        if write && self.ratings.uncertain {
            return Err(
                "Önce analiz ayarlarını yeniden oku. Önceki kaydetme tekrar gönderilmeyecek."
                    .into(),
            );
        }
        let path = config.bridge.clone();
        self.begin(move || {
            let observed = Instant::now();
            let policy = workspace_policy(&path)?;
            let value = crate::overlay::bridge(&path,method,params)?;
            validate_rating_settings(&value)?;
            let revision=value["revision"].as_u64().ok_or("Analiz sürümü doğrulanamadı.")?;
            if workspace_policy(&path)?!=policy || rating_revision(&path)?!=revision {
                return Err("Analiz tercihleri istek sırasında değişti. Güncel ayarları yalnızca yeniden oku; kaydetme isteği tekrar gönderilmedi.".into());
            }
            Ok(Response::Ratings{data:Guarded{value,policy,observed,ratings_revision:Some(revision)},action})
        })?;
        self.ratings.reload = false;
        if write {
            self.receiver_kind = PendingKind::LocalWrite;
            self.ratings.uncertain = true;
            self.invalidate_rating_views();
            self.refresh_projection = false;
            self.ratings.notice = Some(
                "Yerel analiz tercihleri kaydediliyor. Önceki istek otomatik tekrar gönderilmez."
                    .into(),
            );
        }
        Ok(())
    }
    fn rating_event(&mut self, event: usize, config: &Config) -> Result<()> {
        match event {
            900 => {
                self.navigation_state.go(Screen::Ratings);
                if self.ratings.settings.is_null() || self.ratings.reload {
                    self.rating_call(config, "ratingSettings", json!({}), RatingAction::Read)?;
                }
            }
            901 => self.rating_call(config, "ratingSettings", json!({}), RatingAction::Read)?,
            902 => {
                self.ratings.reset_selected_draft()?;
                self.ratings.penalty = Some((
                    self.ratings.settings["revision"]
                        .as_u64()
                        .ok_or("Önce analiz ayarlarını oku.")?,
                    self.ratings.settings["conditionPenalty"].to_string(),
                ));
                self.ratings.notice=Some("Seçili rolün taslağı ve kondisyon tercihi güncel ayarlardan yeniden kuruldu; kayıt yapılmadı.".into());
            }
            903 => {
                let revision = self.ratings.settings["revision"]
                    .as_u64()
                    .ok_or("Önce analiz ayarlarını oku.")?;
                let id = self
                    .ratings
                    .selected
                    .clone()
                    .ok_or("Önce bir analiz rolü seç.")?;
                let draft = self
                    .ratings
                    .drafts
                    .get(&id)
                    .ok_or("Önce rolün taslağını hazırla.")?;
                if draft.revision != revision || revision < self.minimum_ratings_revision {
                    return Err("Bu taslak daha eski ayarlara ait. Ayarları yeniden oku ve taslağı güncel değerlerden kur.".into());
                }
                let weights = rating_draft_values(&draft.weights)?;
                self.rating_call(
                    config,
                    "setRatingWeights",
                    json!({"revision":revision,"roleId":id,"weights":weights}),
                    RatingAction::Role(id),
                )?;
            }
            904 => {
                let revision = self.ratings.settings["revision"]
                    .as_u64()
                    .ok_or("Önce analiz ayarlarını oku.")?;
                let id = self
                    .ratings
                    .selected
                    .clone()
                    .ok_or("Önce bir analiz rolü seç.")?;
                self.rating_call(
                    config,
                    "resetRatingRole",
                    json!({"revision":revision,"roleId":id}),
                    RatingAction::Role(id),
                )?;
            }
            905 => self.ratings.weight_offset = self.ratings.weight_offset.saturating_sub(7),
            906 => {
                if self.ratings.weight_offset + 7 < ATTRIBUTES.len() {
                    self.ratings.weight_offset += 7;
                }
            }
            907 => self.ratings.role_offset = self.ratings.role_offset.saturating_sub(8),
            908 => {
                if self.ratings.role_offset + 8 < self.ratings.roles().len() {
                    self.ratings.role_offset += 8;
                }
            }
            909 => {
                let revision = self.ratings.settings["revision"]
                    .as_u64()
                    .ok_or("Önce analiz ayarlarını oku.")?;
                let (base, text) = self
                    .ratings
                    .penalty
                    .as_ref()
                    .ok_or("Kondisyon tercihini yeniden oku.")?;
                if *base != revision || revision < self.minimum_ratings_revision {
                    return Err(
                        "Kondisyon taslağı daha eski ayarlara ait. Güncel ayarlardan yeniden kur."
                            .into(),
                    );
                }
                let penalty = text
                    .trim()
                    .parse::<u8>()
                    .ok()
                    .filter(|v| *v <= 100)
                    .ok_or("Kondisyon etkisi için 0–100 arasında tam sayı yaz.")?;
                self.rating_call(
                    config,
                    "setSelectionCriteria",
                    json!({"revision":revision,"conditionPenalty":penalty}),
                    RatingAction::Criteria,
                )?;
            }
            910 => {
                let revision = self.ratings.settings["revision"]
                    .as_u64()
                    .ok_or("Önce analiz ayarlarını oku.")?;
                self.rating_call(
                    config,
                    "resetRatingSettings",
                    json!({"revision":revision}),
                    RatingAction::Reset,
                )?;
            }
            911 => {
                self.local_revision()?;
                let path = config.bridge.clone();
                let selection = WorkspaceSelection {
                    player: self.selected,
                    field: None,
                };
                self.begin(move || {
                    Ok(workspace_response(
                        &path,
                        WorkspacePurpose::Projection,
                        selection,
                    ))
                })?;
            }
            920..=927 => {
                let roles = self.ratings.roles();
                let role = roles
                    .get(self.ratings.role_offset + event - 920)
                    .ok_or("Rol listesi yenilendi.")?;
                self.ratings.selected = role["id"].as_str().map(str::to_owned);
                self.ratings.weight_offset = 0;
                if self
                    .ratings
                    .selected
                    .as_ref()
                    .is_some_and(|id| !self.ratings.drafts.contains_key(id))
                {
                    self.ratings.reset_selected_draft()?;
                }
            }
            _ => {}
        }
        Ok(())
    }
    fn rating_input(&mut self, parent: P, key: &str, label: &str, text: &str) -> Result<()> {
        let row = self.row(parent)?;
        let label = self.label(row, label)?;
        self.ui
            .number(&mut self.runtime, label, "width", 260.0, true)?;
        let input = self.input(row, &format!("FM27AssistantRating{key}"))?;
        let object = self.runtime.object(input)?;
        self.ui
            .number(&mut self.runtime, object, "width", 110.0, true)?;
        self.set_input(input, text)?;
        self.ratings.inputs.insert(key.into(), input);
        Ok(())
    }
    fn draw_ratings(&mut self, content: P) -> Result<()> {
        self.paragraph(content,"Asistanın yerel ve deneysel analizini kişiselleştir. Bu ağırlıklar oyuncuların özelliklerini veya FM’nin taktik rollerini değiştirmez; Editör kapalıyken de kullanılabilir.")?;
        let row = self.row(content)?;
        self.command_button(row, "Ayarları yeniden oku", 901)?;
        if !self.ratings_projection_ready {
            self.command_button(row, "Analizi yeniden hesapla", 911)?;
        }
        if let Some(notice) = self.ratings.notice.clone() {
            self.paragraph(content, &notice)?;
        }
        if self.ratings.uncertain {
            self.paragraph(content,"Son kaydetme isteğinin kesin yanıtı alınmadı. Tekrar kaydetmeden önce güncel ayarları yeniden oku; istek otomatik tekrarlanmaz.")?;
        }
        if self.ratings.settings.is_null() {
            return self.paragraph(
                content,
                "Analiz ayarları yükleniyor. Ayarları yeniden oku düğmesini de kullanabilirsin.",
            );
        }
        let settings = self.ratings.settings.clone();
        let revision = settings["revision"]
            .as_u64()
            .ok_or("Analiz sürümü doğrulanamadı.")?;
        self.paragraph(content,"Daha yüksek ağırlık, ilgili özelliğin rol puanına etkisini artırır. 0 özelliği dışarıda bırakır; en az bir özellik seçili olmalı. Hesaplama, gerekli gözlemlerin en az %70’i mevcut olduğunda gösterilir.")?;
        self.heading(content, "Analiz rolü")?;
        let roles = self.ratings.roles();
        for (i, role) in roles
            .iter()
            .skip(self.ratings.role_offset)
            .take(8)
            .enumerate()
        {
            let selected = role["id"].as_str() == self.ratings.selected.as_deref();
            self.command_button(
                content,
                &format!(
                    "{}{} · {}",
                    if selected { "✓ " } else { "" },
                    role["name"].as_str().unwrap_or("Rol"),
                    if role["custom"] == true {
                        "Özel ağırlıklar"
                    } else {
                        "Varsayılan"
                    }
                ),
                920 + i,
            )?;
        }
        let row = self.row(content)?;
        self.command_button(row, "Önceki roller", 907)?;
        self.label(
            row,
            &format!(
                "{}–{} / {}",
                self.ratings.role_offset + 1,
                (self.ratings.role_offset + 8).min(roles.len()),
                roles.len()
            ),
        )?;
        self.command_button(row, "Sonraki roller", 908)?;
        if let Some(role) = self.ratings.current_role() {
            self.heading(content, role["name"].as_str().unwrap_or("Rol ağırlıkları"))?;
            let draft = self
                .ratings
                .selected
                .as_ref()
                .and_then(|id| self.ratings.drafts.get(id));
            let weights = draft.map(|d| d.weights.clone()).unwrap_or_default();
            let current = draft.is_some_and(|d| d.revision == revision)
                && revision >= self.minimum_ratings_revision;
            if !current {
                self.paragraph(content,"Bu rolün korunmuş taslağı eski bir ayara ait. Yeniden kur düğmesiyle güncel değerleri al; diğer rol taslakları korunur.")?;
            }
            for key in ATTRIBUTES.iter().skip(self.ratings.weight_offset).take(7) {
                self.rating_input(
                    content,
                    key,
                    ui_field_label(key),
                    weights.get(*key).map(String::as_str).unwrap_or("0"),
                )?;
            }
            let row = self.row(content)?;
            self.command_button(row, "Önceki özellikler", 905)?;
            self.label(
                row,
                &format!(
                    "{}–{} / 49",
                    self.ratings.weight_offset + 1,
                    (self.ratings.weight_offset + 7).min(49)
                ),
            )?;
            self.command_button(row, "Sonraki özellikler", 906)?;
            let row = self.row(content)?;
            let save = self.command_button(row, "Bu rolün ağırlıklarını kaydet", 903)?;
            self.ui
                .enabled(&mut self.runtime, save, current && !self.ratings.uncertain)?;
            let reset = self.command_button(row, "Bu rolü varsayılana döndür", 904)?;
            self.ui.enabled(
                &mut self.runtime,
                reset,
                !self.ratings.uncertain && revision >= self.minimum_ratings_revision,
            )?;
        }
        self.heading(content, "İlk 11 seçiminde kondisyon etkisi")?;
        self.paragraph(content,"0 kondisyon eksikliğinin puan etkisini kaldırır; daha yüksek değer yorgun oyuncuların seçilme puanını daha fazla düşürür. Oyuncunun gerçek kondisyonu değişmez.")?;
        let penalty = self
            .ratings
            .penalty
            .clone()
            .unwrap_or((revision, settings["conditionPenalty"].to_string()));
        self.rating_input(
            content,
            "conditionPenalty",
            "Kondisyon etkisi · 0–100",
            &penalty.1,
        )?;
        let save = self.command_button(content, "Kondisyon tercihini kaydet", 909)?;
        self.ui.enabled(
            &mut self.runtime,
            save,
            penalty.0 == revision
                && revision >= self.minimum_ratings_revision
                && !self.ratings.uncertain,
        )?;
        self.command_button(
            content,
            "Seçili rol ve kondisyon taslağını güncel ayarlardan yeniden kur",
            902,
        )?;
        let reset =
            self.command_button(content, "Tüm analiz ayarlarını varsayılana döndür", 910)?;
        self.ui.enabled(
            &mut self.runtime,
            reset,
            !self.ratings.uncertain && revision >= self.minimum_ratings_revision,
        )?;
        self.paragraph(content,"Kaydettiğinde takım analizi, oyuncu araması, profil ve karşılaştırma yeniden hesaplanır. Yeni AI yanıtları güncel analizi kullanır; önceki konuşmalar ve tarihli gözlemler geçmiş olarak kalır.")
    }
    fn report_read(&mut self, config: &Config) -> Result<()> {
        let mut params = json!({"action":"workspace","offset":self.reports.offset});
        if let Some(id) = self.reports.selected_report.as_ref() {
            params["reportId"] = json!(id);
        }
        self.report_call(config, params, ReportCall::Read)
    }
    fn report_call(&mut self, config: &Config, mut params: Value, call: ReportCall) -> Result<()> {
        let revision = self.local_revision()?;
        let selection = params["reportId"].as_str().map(str::to_owned);
        params["rosterRevision"] = json!(revision);
        match &call {
            ReportCall::Write { .. } if self.reports.pending.is_some() => {
                return Err(
                    "Önce önceki rapor isteğinin sonucunu kapatıp güncel listeyi oku.".into(),
                );
            }
            ReportCall::Recover { id, revision }
                if self.reports.pending.as_ref().is_none_or(|pending| {
                    pending.resolved
                        || pending.id != *id
                        || pending.revision != *revision
                        || !same_workspace(&pending.policy, &self.policy)
                }) =>
            {
                return Err("Bu çalışma alanında kurtarılacak rapor isteği bulunmuyor.".into());
            }
            _ => {}
        }
        let expected_call = call.clone();
        let path = config.bridge.clone();
        let request_revision = revision.clone();
        let deleting = params["action"] == "delete";
        self.begin(move || {
            let result = (|| {
                let data = guarded_read(&path, "reportTask", params)?;
                let observation = crate::overlay::bridge(&path, "observationStatus", json!({}))?;
                if !observation_ready(&observation, &json!(request_revision))
                    || workspace_policy(&path)? != data.policy
                {
                    return Err(
                        "Rapor isteği sırasında kadro veya bilgi tercihleri değişti.".into(),
                    );
                }
                if data.value["rosterRevision"] != request_revision {
                    return Err("Rapor yanıtı güncel kadroyla eşleşmiyor.".into());
                }
                match &expected_call {
                    ReportCall::Read => {
                        validate_report_workspace(&data.value, &request_revision)?;
                        if selection
                            .as_ref()
                            .is_some_and(|id| data.value["selectedId"] != *id)
                        {
                            return Err("Seçilen rapor yanıtla eşleşmiyor.".into());
                        }
                    }
                    ReportCall::Write { id, .. } => {
                        if data.value["saved"] != true
                            || (if deleting {
                                !data.value["taskId"].is_null()
                            } else {
                                data.value["taskId"] != *id
                            })
                        {
                            return Err("Rapor kaydetme yanıtı doğrulanamadı.".into());
                        }
                    }
                    ReportCall::Recover { revision, .. } => {
                        validate_report_recovery(&data.value, *revision)?;
                    }
                }
                Ok(data)
            })();
            Ok(Response::Reports {
                result,
                revision: request_revision,
                call: expected_call,
                selection,
            })
        })?;
        if let ReportCall::Write { id, revision } = &call {
            self.reports.pending = Some(ReportPending {
                id: id.clone(),
                revision: *revision,
                policy: self.policy.clone(),
                resolved: false,
            });
            self.reports.workspace = Value::Null;
            self.reports.policy = Value::Null;
            self.reports.selected_report = None;
            self.reports.notice =
                Some("Yerel rapor isteği kaydediliyor. Önceki istek otomatik tekrarlanmaz.".into());
        }
        if !matches!(call, ReportCall::Read) {
            self.receiver_kind = PendingKind::LocalWrite;
        }
        self.reports.reload = false;
        Ok(())
    }
    fn finish_report_call(
        &mut self,
        result: Result<Guarded>,
        revision: String,
        call: ReportCall,
        selection: Option<String>,
    ) -> Result<()> {
        match result {
            Err(error) => {
                self.reports.notice = Some(if self.reports.pending.is_some() {
                    format!(
                        "Son yerel isteğin sonucu belirsiz. Önceki isteği kapatıp güncel listeyi oku; kaydetme tekrar gönderilmez. {error}"
                    )
                } else {
                    error
                });
                if matches!(call, ReportCall::Read) && selection.is_some() {
                    // A new capture or deletion can retire the selected report.
                    // One bounded list-only fallback never reruns a report.
                    self.reports.selected_report = None;
                    self.reports.reload = true;
                }
            }
            Ok(data) => match call {
                ReportCall::Write {
                    id,
                    revision: expected,
                }
                | ReportCall::Recover {
                    id,
                    revision: expected,
                } => {
                    if self.reports.pending.as_ref().is_some_and(|pending| {
                        pending.id == id
                            && pending.revision == expected
                            && same_workspace(&pending.policy, &data.policy)
                            && same_workspace(&data.policy, &self.policy_authority)
                    }) {
                        if let Some(pending) = self.reports.pending.as_mut() {
                            pending.resolved = true;
                        }
                        self.reports.selected_report = None;
                        self.reports.workspace = Value::Null;
                        self.reports.reload = true;
                        self.reports.notice=Some("Yerel istek kapatıldı. Güncel görevler ve raporlar okunacak; önceki işlem tekrar uygulanmaz. Oyun verisi değişmedi.".into());
                    }
                }
                ReportCall::Read => {
                    if response_allowed(&data.policy, &self.policy)
                        && self.context_verified
                        && !self.refresh_required
                        && self
                            .roster
                            .as_ref()
                            .is_some_and(|roster| roster.summary["rosterRevision"] == revision)
                    {
                        let recovered = self
                            .reports
                            .pending
                            .as_ref()
                            .filter(|pending| {
                                pending.resolved && same_workspace(&pending.policy, &self.policy)
                            })
                            .map(|pending| pending.id.clone());
                        self.reports.offset = data.value["offset"].as_u64().unwrap_or(0) as usize;
                        self.reports.selected_report =
                            data.value["selectedId"].as_str().map(str::to_owned);
                        self.reports.workspace = data.value;
                        self.reports.policy = self.policy.clone();
                        self.reports.delete_armed = false;
                        self.reports.reload = false;
                        if let Some(id) = recovered {
                            self.reports.pending = None;
                            let task = self.reports.workspace["tasks"]
                                .as_array()
                                .into_iter()
                                .flatten()
                                .find(|task| task["id"] == id)
                                .cloned();
                            self.reports.draft = None;
                            if let Some(task) = task {
                                self.install_report_draft(&task)?;
                            }
                            self.reports.notice=Some("Güncel yerel görev durumu okundu. Önceki istek tekrar gönderilmedi; yeni görev için yeni bir taslak oluşturabilirsin.".into());
                        } else if self.reports.pending.is_some() {
                            self.reports.notice=Some("Liste okundu; önceki isteğin geç yanıtı hâlâ kapatılmalı. Önceki isteği kapat ve güncel durumu oku düğmesini kullan.".into());
                        } else if self.reports.draft.is_some() && !self.report_draft_current() {
                            self.reports.notice=Some("Görevler okundu. Taslağın eski bir sürüme ait; güncel görevden yeniden kur veya yeni görev oluştur.".into());
                        }
                    } else {
                        self.observe_policy(data.policy, data.observed)?;
                        self.reports.reload = true;
                    }
                }
            },
        }
        if self.page.is_some()
            && self.navigation_state.current == Screen::Analysis
            && self.reports.active
        {
            self.render_screen()?;
        }
        Ok(())
    }
    fn install_report_draft(&mut self, task: &Value) -> Result<()> {
        // The caller has saved the current form. An old TextField must not
        // overwrite the newly selected server draft during the next render.
        self.reports.input = None;
        self.reports.draft = Some(ReportDraft {
            id: task["id"]
                .as_str()
                .filter(|id| valid_batch_id(id))
                .ok_or("Rapor görevi kimliği doğrulanamadı.")?
                .into(),
            revision: task["revision"]
                .as_u64()
                .filter(|value| *value > 0)
                .ok_or("Rapor görevi sürümü doğrulanamadı.")?,
            name: task["name"].as_str().ok_or("Rapor adı okunamadı.")?.into(),
            kind: ReportKindUi::parse(&task["kind"])?,
            interval: task["intervalDays"]
                .as_u64()
                .filter(|value| [1, 7, 30].contains(value))
                .ok_or("Rapor aralığı doğrulanamadı.")? as u16,
            enabled: task["enabled"]
                .as_bool()
                .ok_or("Rapor durumu doğrulanamadı.")?,
        });
        self.reports.delete_armed = false;
        Ok(())
    }
    fn report_draft_current(&self) -> bool {
        let Some(draft) = self.reports.draft.as_ref() else {
            return false;
        };
        if self.reports.pending.is_some()
            || self.reports.policy != self.policy
            || self.roster.as_ref().is_none_or(|roster| {
                self.reports.workspace["rosterRevision"] != roster.summary["rosterRevision"]
            })
        {
            return false;
        }
        let current = self.reports.workspace["tasks"]
            .as_array()
            .into_iter()
            .flatten()
            .find(|task| task["id"] == draft.id);
        if draft.revision == 0 {
            current.is_none()
        } else {
            current.is_some_and(|task| task["revision"].as_u64() == Some(draft.revision))
        }
    }
    fn report_event(&mut self, event: usize, config: &Config) -> Result<()> {
        if event == 1500 || event == 1501 {
            self.reports.active = event == 1501;
            self.navigation_state.go(Screen::Analysis);
            if self.reports.active && self.reports.workspace.is_null() {
                self.reports.reload = true;
            }
            return self.render_screen();
        }
        if self.navigation_state.current != Screen::Analysis || !self.reports.active {
            return Err("Önce Takım analizi içindeki Raporlar bölümünü aç.".into());
        }
        self.local_revision()?;
        if event != 1509 {
            self.reports.delete_armed = false;
        }
        if matches!(event,1503..=1509|1513|1520..=1535) && self.reports.pending.is_some() {
            return Err("Önce önceki yerel isteği kapatıp güncel rapor durumunu oku.".into());
        }
        match event {
            1502 => {
                self.reports.selected_report = None;
                self.report_read(config)?;
            }
            1503 => {
                if self.reports.workspace.is_null() || self.reports.policy != self.policy {
                    return Err("Önce güncel görev ve rapor listesini oku.".into());
                }
                let mut bytes = [0u8; 16];
                getrandom::fill(&mut bytes)
                    .map_err(|_| "Yeni rapor görevi kimliği hazırlanamadı.")?;
                self.reports.input = None;
                self.reports.draft = Some(ReportDraft {
                    id: bytes.iter().map(|value| format!("{value:02x}")).collect(),
                    revision: 0,
                    name: String::new(),
                    kind: ReportKindUi::Fitness,
                    interval: 7,
                    enabled: self.reports.workspace["periodicReady"] == true,
                });
            }
            1504..=1506 => {
                let periodic = self.reports.workspace["periodicReady"] == true;
                let draft = self
                    .reports
                    .draft
                    .as_mut()
                    .ok_or("Önce yeni görev oluştur veya kayıtlı görev seç.")?;
                match event {
                    1504 => {
                        draft.kind = if draft.kind == ReportKindUi::Fitness {
                            ReportKindUi::SquadSummary
                        } else {
                            ReportKindUi::Fitness
                        }
                    }
                    1505 => {
                        if !periodic {
                            return Err("Kalıcı kariyer kimliği doğrulanmadığı için günler arası otomatik takvim henüz kullanılamıyor.".into());
                        }
                        draft.interval = match draft.interval {
                            1 => 7,
                            7 => 30,
                            _ => 1,
                        }
                    }
                    1506 => {
                        if !periodic && !draft.enabled {
                            return Err("Kalıcı kariyer kimliği doğrulanmadığı için günler arası otomatik takvim henüz kullanılamıyor. Görevi kapalı kaydedip son yüklü gözlemden şimdi rapor üretebilirsin.".into());
                        }
                        draft.enabled = !draft.enabled;
                    }
                    _ => {}
                }
            }
            1507 => {
                if !self.report_draft_current() {
                    return Err(
                        "Görev taslağı güncel değil. Listeyi oku ve taslağı güncel görevden kur."
                            .into(),
                    );
                }
                let draft = self
                    .reports
                    .draft
                    .as_ref()
                    .ok_or("Önce rapor görevi hazırla.")?;
                if draft.enabled && self.reports.workspace["periodicReady"] != true {
                    return Err("Bu bağlantıda otomatik takvim kullanılamıyor. Görevi kapalı kaydedip Şimdi rapor üret seçeneğini kullan.".into());
                }
                let name = draft.name.trim();
                if name.is_empty()
                    || name.len() > 120
                    || name.chars().count() > 60
                    || name.chars().any(char::is_control)
                {
                    return Err("Rapor adı en fazla 60 karakter / 120 bayt olmalı; boş veya satır sonu içeremez.".into());
                }
                let (id, expected) = (draft.id.clone(), draft.revision);
                let params = json!({"action":"save","id":id,"revision":expected,"name":name,"kind":draft.kind.key(),"intervalDays":draft.interval,"enabled":draft.enabled});
                self.report_call(
                    config,
                    params,
                    ReportCall::Write {
                        id,
                        revision: expected,
                    },
                )?;
            }
            1508 | 1509 => {
                if !self.report_draft_current() {
                    return Err("Önce güncel kayıtlı rapor görevini seç.".into());
                }
                let draft = self
                    .reports
                    .draft
                    .as_ref()
                    .filter(|draft| draft.revision > 0)
                    .ok_or("Bu taslak henüz kayıtlı bir görev değil.")?;
                let (id, revision) = (draft.id.clone(), draft.revision);
                if event == 1509 && !self.reports.delete_armed {
                    self.reports.delete_armed = true;
                } else {
                    self.report_call(config,json!({"action":if event==1508{"run"}else{"delete"},"id":id,"revision":revision}),ReportCall::Write{id,revision})?;
                    self.reports.delete_armed = false;
                }
            }
            1510 | 1511 => {
                let total = self.reports.workspace["totalReports"].as_u64().unwrap_or(0) as usize;
                if event == 1510 {
                    self.reports.offset = self.reports.offset.saturating_sub(10);
                } else if self.reports.offset + 10 < total {
                    self.reports.offset += 10;
                }
                self.reports.selected_report = None;
                self.report_read(config)?;
            }
            1513 => {
                let id = self
                    .reports
                    .draft
                    .as_ref()
                    .map(|draft| draft.id.clone())
                    .ok_or("Önce kayıtlı görev seç.")?;
                let task = self.reports.workspace["tasks"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .find(|task| task["id"] == id)
                    .cloned()
                    .ok_or("Bu görev güncel listede yok. Yeni görev oluşturabilirsin.")?;
                self.install_report_draft(&task)?;
            }
            1514 => {
                let pending = self
                    .reports
                    .pending
                    .as_ref()
                    .filter(|pending| !pending.resolved)
                    .ok_or("Kapatılacak belirsiz rapor isteği yok.")?;
                let (id, revision) = (pending.id.clone(), pending.revision);
                self.report_call(
                    config,
                    json!({"action":"recover","id":id,"revision":revision}),
                    ReportCall::Recover { id, revision },
                )?;
            }
            1520..=1535 => {
                let task = self.reports.workspace["tasks"]
                    .as_array()
                    .and_then(|tasks| tasks.get(event - 1520))
                    .cloned()
                    .ok_or("Görev listesi yenilendi.")?;
                self.install_report_draft(&task)?;
            }
            1540..=1549 => {
                let id = self.reports.workspace["reports"]
                    .as_array()
                    .and_then(|reports| reports.get(event - 1540))
                    .and_then(|report| report["id"].as_str())
                    .ok_or("Rapor listesi yenilendi.")?
                    .to_owned();
                self.reports.selected_report = Some(id);
                self.report_read(config)?;
            }
            _ => return Err("Rapor işlemi tanınmadı.".into()),
        }
        self.render_screen()
    }
    fn draw_reports(&mut self, content: P) -> Result<()> {
        self.heading(content, "Yerel gözlem raporları")?;
        let workspace = self.reports.workspace.clone();
        let periodic = workspace["periodicReady"] == true;
        self.paragraph(content,"Bu raporlar yalnız son yüklenen kadro gözleminden hazırlanır. Oyun yeniden taranmaz, AI çağrısı yapılmaz ve oyun verisi değiştirilmez. Editörün açık olması gerekmez.")?;
        if workspace.is_null() {
            self.paragraph(content,"Otomatik takvimin kullanılabilirliği görev listesi okunduğunda gösterilecek. Şimdi rapor üret yalnız son yüklü gözlemi kullanır.")?;
        } else if periodic {
            self.paragraph(content,"Otomatik takvim kullanılabilir. 1, 7 veya 30 oyun günü aralığı, yeni kadro gözlemi geldiğinde değerlendirilir. Tarih atlandığında yalnız gerçekten gözlenen gün için rapor oluşur; aradaki günler uydurulmaz.")?;
        } else {
            self.paragraph(content, "Son yüklü gözlemden şimdi rapor üretebilirsin. Otomatik takvim için FM’de açık bir kariyerin kadrosunu Load Game ile oku.")?;
        }
        if let Some(notice) = self.reports.notice.clone() {
            self.paragraph(content, &notice)?;
        }
        let row = self.row(content)?;
        self.template_button(row, "Görevleri ve raporları yeniden oku", 1502, true)?;
        self.template_button(
            row,
            "Yeni rapor görevi",
            1503,
            self.reports.pending.is_none() && !workspace.is_null(),
        )?;
        if let Some(pending) = self.reports.pending.as_ref() {
            let resolved = pending.resolved;
            self.paragraph(content,if resolved {"Önceki istek kapatıldı. Yeni işlem için güncel görev listesinin okunması bekleniyor."}else{"Önceki yerel isteğin sonucu belirsiz. Listeyi okumak tek başına geç bir kaydetme isteğini kapatmaz; aşağıdaki işlem eski isteği tekrar göndermeden kapatır, ardından güncel liste okunur."})?;
            if !resolved {
                self.template_button(
                    content,
                    "Önceki isteği kapat ve güncel durumu oku",
                    1514,
                    true,
                )?;
            }
        }
        if workspace.is_null() {
            self.paragraph(content,"Görev ve rapor listesi henüz okunmadı. Son yüklü kadro gözlemi kullanılacak; oyun yeniden taranmaz.")?;
        } else {
            let tasks = workspace["tasks"].as_array().cloned().unwrap_or_default();
            self.heading(content, &format!("Rapor görevlerin · {}/16", tasks.len()))?;
            for (index, task) in tasks.iter().enumerate() {
                let row = self.row(content)?;
                let selected = self
                    .reports
                    .draft
                    .as_ref()
                    .is_some_and(|draft| task["id"] == draft.id);
                self.template_button(
                    row,
                    &format!(
                        "{}{}",
                        if selected { "Seçili · " } else { "" },
                        task["name"].as_str().unwrap_or("Rapor")
                    ),
                    1520 + index,
                    self.reports.pending.is_none(),
                )?;
                self.label(
                    row,
                    &format!(
                        "{} · {} oyun günü · {}",
                        ReportKindUi::parse(&task["kind"])?.label(),
                        task["intervalDays"],
                        if task["enabled"] == true {
                            "Açık"
                        } else {
                            "Kapalı"
                        }
                    ),
                )?;
                self.paragraph(
                    content,
                    &format!(
                        "Son rapor: {} · Sonraki uygun oyun tarihi: {}",
                        task["lastGameDate"].as_str().unwrap_or("Henüz yok"),
                        if periodic && task["enabled"] == true {
                            task["nextGameDate"]
                                .as_str()
                                .unwrap_or("Sonraki yeni gözlem")
                        } else {
                            "Otomatik takvim kapalı"
                        }
                    ),
                )?;
                if task["clockBehind"] == true {
                    self.paragraph(content,"Yüklü oyun tarihi bu görevin önceki raporundan geride; otomatik rapor takvimi bekliyor.")?;
                }
            }
            if tasks.is_empty() {
                self.paragraph(
                    content,
                    "Henüz rapor görevi yok. Yeni rapor görevi ile başlayabilirsin.",
                )?;
            }
        }
        if let Some(draft) = self.reports.draft.clone() {
            self.heading(
                content,
                if draft.revision == 0 {
                    "Yeni görev taslağı"
                } else {
                    "Seçili görevin ayar taslağı"
                },
            )?;
            self.paragraph(content, "Görev adı · en fazla 60 karakter")?;
            let input = self.input(content, "FM27AssistantReportName")?;
            self.reports.input = Some(input);
            self.set_input(input, &draft.name)?;
            let input_object = self.runtime.object(input)?;
            self.ui.enabled(
                &mut self.runtime,
                input_object,
                self.reports.pending.is_none(),
            )?;
            let row = self.row(content)?;
            let editable = self.reports.pending.is_none();
            self.template_button(row, &format!("Tür: {}", draft.kind.label()), 1504, editable)?;
            self.template_button(
                row,
                &format!("Aralık: {} oyun günü", draft.interval),
                1505,
                editable && periodic,
            )?;
            self.template_button(
                row,
                if draft.enabled {
                    "Takvim: açık"
                } else {
                    "Takvim: kapalı"
                },
                1506,
                editable && (periodic || draft.enabled),
            )?;
            self.paragraph(content,if draft.enabled && periodic {"Görevi ilk kez açık olarak kaydedersen son yüklü gözlemden ilk rapor hemen hazırlanır. Sonraki raporlar yeni gözlem geldiğinde oyun tarihine göre oluşur."}else{"Görev kaydedilir; otomatik takvim kapalı kalır. Şimdi rapor üret ayrı ve açık bir işlemdir."})?;
            let current = self.report_draft_current();
            let row = self.row(content)?;
            self.template_button(
                row,
                "Görev taslağını kaydet",
                1507,
                current && (periodic || !draft.enabled),
            )?;
            self.template_button(
                row,
                "Taslağı güncel görevden kur",
                1513,
                editable && draft.revision > 0 && !workspace.is_null(),
            )?;
            if draft.revision > 0 {
                self.template_button(
                    content,
                    "Son yüklü gözlemden şimdi rapor üret",
                    1508,
                    current,
                )?;
                self.paragraph(content,"Şimdi üret kayıtlı görev ayarlarını ve son yüklü gözlemi kullanır. Taslaktaki değişiklikleri önce kaydet. Aynı oyun günü için ikinci bir rapor üretilmez.")?;
                let name = workspace["tasks"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .find(|task| task["id"] == draft.id)
                    .and_then(|task| task["name"].as_str())
                    .unwrap_or("seçili görev");
                self.template_button(
                    content,
                    if self.reports.delete_armed {
                        "Onayla: görevi ve tüm raporlarını sil"
                    } else {
                        "Görevi ve tüm raporlarını sil…"
                    },
                    1509,
                    current,
                )?;
                if self.reports.delete_armed {
                    self.paragraph(content,&format!("‘{name}’ görevi ve ona ait tüm raporlar silinecek. Onayla düğmesine tekrar basman gerekir. Sepet ve oyun verileri bu işlemden etkilenmez."))?;
                }
            }
            if !current && self.reports.pending.is_none() {
                self.paragraph(content,"Kaydetmek için güncel görev listesini oku. Kayıtlı ayarlar değiştiyse taslağı güncel görevden yeniden kur.")?;
            }
        }
        self.heading(content, "Kaydedilmiş gözlem raporları")?;
        if !workspace.is_null() {
            let reports = workspace["reports"].as_array().cloned().unwrap_or_default();
            self.paragraph(
                content,
                &format!(
                    "{} rapor · sayfa {}",
                    workspace["totalReports"],
                    self.reports.offset / 10 + 1
                ),
            )?;
            for (index, report) in reports.iter().enumerate() {
                self.template_button(
                    content,
                    &format!(
                        "{} · {} · {}",
                        report["gameDate"].as_str().unwrap_or("Tarih bilinmiyor"),
                        report["taskName"].as_str().unwrap_or("Rapor"),
                        ReportKindUi::parse(&report["kind"])?.label()
                    ),
                    1540 + index,
                    true,
                )?;
            }
            let row = self.row(content)?;
            self.template_button(row, "Önceki raporlar", 1510, self.reports.offset > 0)?;
            self.template_button(
                row,
                "Sonraki raporlar",
                1511,
                workspace["totalReports"]
                    .as_u64()
                    .is_some_and(|total| (self.reports.offset + 10) < total as usize),
            )?;
            let selected = &workspace["selected"];
            if !selected.is_null() {
                self.heading(content, selected["taskName"].as_str().unwrap_or("Rapor"))?;
                self.paragraph(
                    content,
                    &format!(
                        "{} · Oyun tarihi: {} · Gözlem zamanı: {}",
                        selected["club"].as_str().unwrap_or("Kulüp"),
                        selected["gameDate"].as_str().unwrap_or("Bilinmiyor"),
                        selected["observedAt"].as_str().unwrap_or("Bilinmiyor")
                    ),
                )?;
                self.paragraph(
                    content,
                    &format!(
                        "Kaynak: {} · {}",
                        match selected["source"].as_str() {
                            Some("live") => "Açık oyundan yüklenmiş gözlem",
                            Some("manual") => "Elle yüklenmiş gözlem",
                            Some("demo") => "Örnek veri",
                            _ => "Doğrulanamadı",
                        },
                        if selected["rosterRevision"] == workspace["rosterRevision"] {
                            "Son yüklü gözleme ait rapor"
                        } else {
                            "Önceki gözleme ait tarihli rapor"
                        }
                    ),
                )?;
                self.paragraph(content,"Bu rapor belirtilen gözlemin kaydıdır; oyunun bu andaki durumunu yeniden okumaz.")?;
                for line in selected["summary"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(Value::as_str)
                {
                    self.paragraph(content, line)?;
                }
                for player in selected["players"].as_array().into_iter().flatten() {
                    self.paragraph(
                        content,
                        &format!(
                            "{} · {}",
                            player["name"].as_str().unwrap_or("Oyuncu"),
                            player["note"].as_str().unwrap_or("")
                        ),
                    )?;
                }
                if selected["omittedPlayers"]
                    .as_u64()
                    .is_some_and(|count| count > 0)
                {
                    self.paragraph(
                        content,
                        &format!(
                            "{} oyuncu bu kısa listede gösterilmedi.",
                            selected["omittedPlayers"]
                        ),
                    )?;
                }
            } else {
                self.paragraph(content,"Bu çalışma alanında görünür, kaydedilmiş rapor yok. Gelecekteki oyun tarihlerine ait raporlar geri tarihli bir gözlemde gösterilmez.")?;
            }
            self.paragraph(content, workspace["statusNote"].as_str().unwrap_or(""))?;
        }
        Ok(())
    }
    fn draw_settings(&mut self, content: P) -> Result<()> {
        self.draw_appearance(content)?;
        self.heading(content, "Kariyere özel bilgi ve düzenleme izinleri")?;
        if !self.context_verified || self.policy.is_null() {
            return self.paragraph(content, "Editör ve gizli bilgi tercihleri için önce Load Game ile açık kariyerini yükle. Görünüm tercihlerin bu izinleri değiştirmez.");
        }
        let editor = self.policy["editorEnabled"] == true;
        let hidden = self.policy["hiddenInformation"] == true;
        self.paragraph(
            content,
            if editor {
                "Editör / Hile özellikleri: AÇIK"
            } else {
                "Editör / Hile özellikleri: KAPALI"
            },
        )?;
        self.command_button(
            content,
            if editor {
                "Editörü kapat"
            } else {
                "Editörü aç"
            },
            8,
        )?;
        self.paragraph(
            content,
            if hidden {
                "Gizli CA/PA ve kişilik bilgileri: AÇIK"
            } else {
                "Gizli CA/PA ve kişilik bilgileri: KAPALI"
            },
        )?;
        let toggle = self.command_button(
            content,
            if hidden {
                "Gizli bilgileri kapat"
            } else {
                "Gizli bilgileri aç"
            },
            9,
        )?;
        self.ui.enabled(&mut self.runtime, toggle, editor)?;
        self.paragraph(content,"Bu tercih bilgi erişimini ve düzenleme yetkisini yönetir. Editörü kapatmak daha önce uygulanmış değişiklikleri geri almaz.")?;
        Ok(())
    }
    fn appearance_call(&mut self, config: &Config, action: AppearanceAction) -> Result<()> {
        if self.appearance.receiver.is_some() {
            return Err("Görünüm isteğinin sonucu bekleniyor.".into());
        }
        let write = action != AppearanceAction::Read;
        if write && self.appearance.uncertain {
            return Err(
                "Önce güncel görünüm tercihlerini oku; önceki kaydetme tekrar gönderilmeyecek."
                    .into(),
            );
        }
        let revision = self.appearance.settings["revision"].as_u64();
        let draft = self.appearance.draft;
        let (method, params, wanted) = match action {
            AppearanceAction::Read => ("appearanceSettings", json!({}), None),
            AppearanceAction::Save => {
                let revision = revision
                    .filter(|revision| Some(*revision) == self.appearance.draft_revision)
                    .ok_or("Taslağın sürümü güncel değil. Güncel ayarlardan yeniden kur.")?;
                (
                    "setAppearanceSettings",
                    json!({"revision":revision,"textScale":appearance_scale_value(draft.scale),"rowDensity":if draft.compact {"compact"} else {"normal"},"highContrast":draft.contrast}),
                    Some(draft),
                )
            }
            AppearanceAction::Reset => (
                "resetAppearanceSettings",
                json!({"revision":revision.ok_or("Önce görünüm tercihlerini oku.")?}),
                Some(NativeAppearance::default()),
            ),
        };
        let path = config.bridge.clone();
        let (sender, receiver) = mpsc::sync_channel(1);
        std::thread::Builder::new().name("fm27-appearance-preferences".into()).spawn(move || {
            let result = (|| {
                let (value, host) = crate::overlay::bridge_bound(&path, method, params)?;
                let actual = NativeAppearance::from_value(&value)?;
                if let Some(wanted) = wanted {
                    if Some(value["revision"].as_u64().ok_or("Görünüm sürümü doğrulanamadı.")?) != revision.and_then(|revision| revision.checked_add(1)) || actual != wanted {
                        return Err("Kaydetme yanıtı doğrulanamadı. Güncel tercihleri yalnızca yeniden oku.".into());
                    }
                }
                Ok(AppearanceReply { value, host, action })
            })();
            let _ = sender.send(result);
        }).map_err(|_| "Görünüm isteği başlatılamadı.")?;
        self.appearance.receiver = Some(receiver);
        self.appearance.reload = false;
        if write {
            self.appearance.uncertain = true;
            self.appearance.notice =
                Some("Görünüm tercihleri kaydediliyor. İstek otomatik tekrar gönderilmez.".into());
        }
        self.refresh_appearance_widgets()
    }
    fn update_appearance(&mut self, config: &Config) -> Result<()> {
        if let Some(result) = take_result(&mut self.appearance.receiver) {
            match result {
                Ok(reply) => {
                    let known_host = self.policy_authority["hostInstance"].as_str();
                    if self.retired_hosts.contains(&reply.host)
                        || known_host.is_some_and(|host| host != reply.host)
                    {
                        self.appearance.reload = true;
                        self.appearance.notice = Some("Asistan bağlantısı değişti. Güncel görünüm tercihleri okunacak; kaydetme tekrar gönderilmez.".into());
                    } else {
                        if self.appearance.host != reply.host {
                            self.appearance.minimum_revision = 0;
                            self.appearance.host = reply.host;
                        }
                        let revision = reply.value["revision"]
                            .as_u64()
                            .ok_or("Görünüm sürümü doğrulanamadı.")?;
                        if revision >= self.appearance.minimum_revision {
                            let applied = NativeAppearance::from_value(&reply.value)?;
                            let written = reply.action != AppearanceAction::Read;
                            self.appearance.minimum_revision = revision;
                            self.appearance.settings = reply.value;
                            self.appearance.uncertain = false;
                            if written || self.appearance.draft_revision.is_none() {
                                self.appearance.draft = applied;
                                self.appearance.draft_revision = Some(revision);
                                self.appearance.dirty = false;
                            }
                            self.appearance.notice = Some(if written {
                                "Asistan görünüm tercihleri kaydedildi. Oyun verisi ve düzenleme izinleri değişmedi."
                            } else if self.appearance.draft_revision != Some(revision) {
                                "Güncel görünüm uygulandı. Ekrandaki taslak önceki sürümde kaldı; değiştirmek için Taslağı güncel tercihlerden kur’u seç."
                            } else if self.appearance.dirty {
                                "Güncel tercihler okundu. Yerel taslağın korundu; sürümü eskidiyse güncel ayarlardan yeniden kur."
                            } else { "Güncel Asistan görünüm tercihleri okundu." }.into());
                            // Reapply only recorded styles on retained Assistant-owned
                            // objects. No tree rebuild, form reset or action replay.
                            if self
                                .ui
                                .apply_appearance(&mut self.runtime, applied)
                                .is_err()
                            {
                                self.appearance.notice = Some("Tercihler okundu; görünümün bir bölümü güncellenemedi. Asistan’ı yeniden açabilirsin.".into());
                            }
                        }
                    }
                }
                Err(error) => {
                    self.appearance.notice = Some(if self.appearance.uncertain {
                        format!(
                            "Son kaydetmenin yanıtı belirsiz. Güncel tercihleri yeniden oku; kaydetme tekrar gönderilmez. {error}"
                        )
                    } else {
                        format!("Görünüm tercihleri okunamadı. Yeniden okuyabilirsin. {error}")
                    })
                }
            }
            self.refresh_appearance_widgets()?;
        }
        if self.page.is_some() && self.appearance.reload && self.appearance.receiver.is_none() {
            if let Err(error) = self.appearance_call(config, AppearanceAction::Read) {
                self.appearance.reload = false;
                self.appearance.notice = Some(error);
                self.refresh_appearance_widgets()?;
            }
        }
        Ok(())
    }
    fn appearance_event(&mut self, event: usize, config: &Config) -> Result<()> {
        if self.navigation_state.current != Screen::Settings {
            return Err("Görünüm tercihleri sayfasını aç.".into());
        }
        match event {
            1300 => return self.appearance_call(config, AppearanceAction::Read),
            1304 => return self.appearance_call(config, AppearanceAction::Save),
            1305 => return self.appearance_call(config, AppearanceAction::Reset),
            1301..=1303 | 1306 => {
                if self.appearance.receiver.is_some()
                    || self.appearance.uncertain
                    || self.appearance.settings.is_null()
                {
                    return Err(
                        "Önce güncel görünüm tercihlerini oku ve isteğin tamamlanmasını bekle."
                            .into(),
                    );
                }
                if event == 1306 {
                    self.appearance.draft =
                        NativeAppearance::from_value(&self.appearance.settings)?;
                    self.appearance.draft_revision = self.appearance.settings["revision"].as_u64();
                    self.appearance.dirty = false;
                } else {
                    match event {
                        1301 => {
                            self.appearance.draft.scale = if self.appearance.draft.scale == 1.0 {
                                1.15
                            } else if self.appearance.draft.scale == 1.15 {
                                1.3
                            } else {
                                1.0
                            }
                        }
                        1302 => self.appearance.draft.compact = !self.appearance.draft.compact,
                        1303 => self.appearance.draft.contrast = !self.appearance.draft.contrast,
                        _ => unreachable!(),
                    }
                    self.appearance.dirty = true;
                }
            }
            _ => return Err("Görünüm işlemi tanınmadı.".into()),
        }
        self.refresh_appearance_widgets()
    }
    fn refresh_appearance_widgets(&mut self) -> Result<()> {
        let busy = self.appearance.receiver.is_some();
        let editable = !busy && !self.appearance.uncertain && !self.appearance.settings.is_null();
        let current =
            self.appearance.draft_revision == self.appearance.settings["revision"].as_u64();
        let draft = self.appearance.draft;
        for (handle, text) in [
            (
                self.appearance.widgets.status,
                self.appearance.notice.clone().unwrap_or_else(|| {
                    if busy {
                        "Görünüm tercihleri okunuyor…"
                    } else {
                        "Görünüm tercihlerini oku."
                    }
                    .into()
                }),
            ),
            (
                self.appearance.widgets.scale,
                format!("Yazı boyutu · %{}", (draft.scale * 100.0).round() as u16),
            ),
            (
                self.appearance.widgets.density,
                format!(
                    "Satır aralığı · {}",
                    if draft.compact { "Sık" } else { "Normal" }
                ),
            ),
            (
                self.appearance.widgets.contrast,
                format!(
                    "Yüksek kontrast · {}",
                    if draft.contrast { "Açık" } else { "Kapalı" }
                ),
            ),
        ] {
            if let Some(handle) = handle {
                let object = self.runtime.object(handle)?;
                self.ui.text(&mut self.runtime, object, &text)?;
            }
        }
        for (handle, enabled) in [
            (self.appearance.widgets.scale, editable),
            (self.appearance.widgets.density, editable),
            (self.appearance.widgets.contrast, editable),
            (
                self.appearance.widgets.save,
                editable && current && self.appearance.dirty,
            ),
            (self.appearance.widgets.reset, editable),
            (self.appearance.widgets.read, !busy),
            (self.appearance.widgets.restore, editable),
        ] {
            if let Some(handle) = handle {
                let object = self.runtime.object(handle)?;
                self.ui.enabled(&mut self.runtime, object, enabled)?;
            }
        }
        Ok(())
    }
    fn draw_appearance(&mut self, content: P) -> Result<()> {
        self.heading(content, "Asistan görünümü")?;
        self.paragraph(content, "Yalnız Asistan sayfalarının yazı boyutu, satır aralığı ve kontrastı değişir. Tercihler bu Mac’te saklanır; oyun ayarlarını veya Editör izinlerini etkilemez. Taslağı Kaydet ile uygula.")?;
        let status = self.label(content, "Görünüm tercihleri")?;
        self.ui.enumeration(
            &mut self.runtime,
            status,
            "whiteSpace",
            "WhiteSpace",
            "Normal",
        )?;
        self.appearance.widgets.status = Some(self.keep(status)?);
        for (event, text) in [
            (1301, "Yazı boyutu"),
            (1302, "Satır aralığı"),
            (1303, "Yüksek kontrast"),
            (1304, "Görünümü kaydet"),
            (1305, "Görünümü varsayılana döndür"),
            (1300, "Güncel görünüm tercihlerini oku"),
            (1306, "Taslağı güncel tercihlerden kur"),
        ] {
            let button = self.command_button(content, text, event)?;
            self.ui
                .number(&mut self.runtime, button, "width", 340.0, true)?;
            let handle = self.keep(button)?;
            match event {
                1301 => self.appearance.widgets.scale = Some(handle),
                1302 => self.appearance.widgets.density = Some(handle),
                1303 => self.appearance.widgets.contrast = Some(handle),
                1304 => self.appearance.widgets.save = Some(handle),
                1305 => self.appearance.widgets.reset = Some(handle),
                1300 => self.appearance.widgets.read = Some(handle),
                1306 => self.appearance.widgets.restore = Some(handle),
                _ => unreachable!(),
            }
        }
        self.paragraph(content, "Kaydetme yanıtı alınamazsa güncel tercihleri yeniden oku. Önceki kaydetme otomatik tekrarlanmaz; diğer sayfalardaki formlar ve işlemler korunur.")?;
        self.refresh_appearance_widgets()
    }
    fn draw_cart(&mut self, content: P) -> Result<()> {
        self.paragraph(content, "Birden çok oyuncu ve kulüp alanını burada biriktirip tek Kaydet ile uygulayabilirsin. Adımlar sırayla ve ayrı ayrı doğrulanır; toplu işlem tek bir geri alınamaz oyun işlemi sayılmaz.")?;
        if !self.drafts.is_empty() {
            self.heading(
                content,
                &format!("Hazır taslaklar · {}/16", self.drafts.len()),
            )?;
            let show_values = self.context_verified && self.policy["editorEnabled"] == true;
            for (index, draft) in self.drafts.clone().iter().enumerate() {
                let field = draft.request["field"].as_str().unwrap_or("");
                let row = self.row(content)?;
                self.label(
                    row,
                    &format!("{}. {} · {}", index + 1, draft.name, ui_field_label(field)),
                )?;
                let remove = self.command_button(row, "Çıkar", 40 + index)?;
                self.ui
                    .enabled(&mut self.runtime, remove, !self.batch_active)?;
                if show_values && (!private_edit(field) || self.policy["hiddenInformation"] == true)
                {
                    self.paragraph(
                        content,
                        &format!(
                            "{} → {} · {}",
                            display_value(&draft.request["expectedBefore"]["value"]),
                            display_value(&draft.request["requestedAfter"]["value"]),
                            crate::workspace::unit_label(
                                draft.request["requestedAfter"]["unit"]
                                    .as_str()
                                    .unwrap_or("")
                            )
                        ),
                    )?;
                } else {
                    self.paragraph(
                        content,
                        "Taslak değerler bu bilgi tercihi veya oturum durumunda gösterilmiyor.",
                    )?;
                }
            }
            let buttons = self.row(content)?;
            let save = self.command_button(buttons, "Tüm taslakları Kaydet", 29)?;
            self.ui.enabled(
                &mut self.runtime,
                save,
                show_values
                    && !self.batch_active
                    && !self.refresh_required
                    && self.roster.is_some()
                    && same_workspace(&self.draft_policy, &self.policy_authority),
            )?;
            let clear = self.command_button(buttons, "Taslakları temizle", 32)?;
            self.ui
                .enabled(&mut self.runtime, clear, !self.batch_active)?;
        } else if !self.batch_active {
            self.paragraph(content, "Henüz taslak yok. Oyuncu veya kulüp düzenleme ekranında yeni değeri yazıp Taslağa ekle’yi seç.")?;
        }
        let batch = self.batch.clone();
        if batch["state"] == "absent" {
            self.paragraph(content, "Önceki toplu istek kapatılmış. Yeni kayıt için alanları yeniden okuyarak yeni taslaklar hazırla.")?;
        } else if !batch.is_null() {
            self.heading(
                content,
                if self.batch_active {
                    "Toplu kayıt devam ediyor"
                } else {
                    "Toplu kayıt sonuçları"
                },
            )?;
            self.paragraph(
                content,
                &format!(
                    "{}/{} adım tamamlandı · {} değişiklik doğrulandı",
                    batch["finished"], batch["total"], batch["confirmed"]
                ),
            )?;
            if batch["cancelRequested"] == true {
                self.paragraph(
                    content,
                    "Yeni adımlar başlatılmayacak. Başlamış adımın kesin sonucu bekleniyor.",
                )?;
            }
            for item in batch["items"].as_array().into_iter().flatten().take(16) {
                let index = item["index"].as_u64().unwrap_or(0) as usize;
                let field = item["field"].as_str().unwrap_or("");
                let name = if self.context_verified
                    && same_workspace(&self.batch_policy, &self.policy_authority)
                {
                    self.batch_labels
                        .get(index)
                        .map(String::as_str)
                        .unwrap_or("Seçilen hedef")
                } else {
                    "Seçilen hedef"
                };
                let state = match item["state"].as_str().unwrap_or("") {
                    "queued" => "Sırada",
                    "running" => "Doğrulanıyor",
                    "confirmed" => "Oyunda doğrulandı",
                    "rejected" => "Uygulanmadı",
                    "skipped" => "Atlandı",
                    "cancelled" => "Başlatılmadan durduruldu",
                    "indeterminate" | "interrupted" => "Sonuç belirsiz · yeniden uygulama",
                    _ => "Durum bilinmiyor",
                };
                self.paragraph(
                    content,
                    &format!(
                        "{}. {} · {} · {}",
                        index + 1,
                        name,
                        ui_field_label(field),
                        state
                    ),
                )?;
                if item["state"] == "confirmed" {
                    self.paragraph(content, if item["refreshCurrent"] == true { "Bu değişiklik güncel kadro görünümüne aktarıldı." }
                        else if item["refreshConfirmed"] == true { "Bu adımda tam okuma doğrulandı; sonraki adımlar kadroyu yeniden güncelledi." }
                        else { "Yazma doğrulandı; görünümün ayrıca yenilenmesi gerekiyor." })?;
                    let completion = &item["completion"];
                    let before = &completion["request"]["expectedBefore"]["value"];
                    let after = &completion["request"]["requestedAfter"]["value"];
                    if self.context_verified
                        && self.policy["editorEnabled"] == true
                        && (!private_edit(field) || self.policy["hiddenInformation"] == true)
                        && completion["redacted"] != true
                        && !before.is_null()
                        && !after.is_null()
                    {
                        self.paragraph(
                            content,
                            &format!(
                                "Doğrulanan değer: {} → {}",
                                display_value(before),
                                display_value(after)
                            ),
                        )?;
                    }
                }
                if let Some(message) = item["message"]
                    .as_str()
                    .filter(|message| !message.is_empty())
                {
                    self.paragraph(content, message)?;
                }
            }
        } else if self.batch_id.is_some() {
            self.paragraph(
                content,
                "Toplu işlemin güncel durumu bekleniyor. Kaydet isteği tekrar gönderilmez.",
            )?;
        }
        if self.batch_id.is_some() {
            let buttons = self.row(content)?;
            self.command_button(buttons, "Durumu yenile", 30)?;
            if self.batch_active {
                let stop = self.command_button(buttons, "Sonraki adımları durdur", 31)?;
                self.ui
                    .enabled(&mut self.runtime, stop, batch["cancelRequested"] != true)?;
            }
        }
        if self.refresh_required
            && !self.batch_active
            && self.context_verified
            && self.receiver.is_none()
        {
            self.command_button(content, "Güncel görünümü yalnızca oku", 18)?;
        }
        self.paragraph(content, "Uygulanan değişiklikleri kariyer dosyasında tutmak için FM’den kaydet. Belirsiz bir sonucu yeniden göndermeden önce yalnızca güncel veriyi oku.")
    }
    fn local_input(&mut self, parent: P, key: &str, label: &str, width: f32) -> Result<()> {
        let column = self.create(ELEMENT, Some(parent))?;
        self.ui
            .number(&mut self.runtime, column, "width", width, true)?;
        self.ui
            .number(&mut self.runtime, column, "marginRight", 10.0, true)?;
        self.label(column, label)?;
        let input = self.input(column, &format!("FM27AssistantFilter{key}"))?;
        let object = self.runtime.object(input)?;
        self.ui
            .number(&mut self.runtime, object, "height", 34.0, true)?;
        if let Some(value) = self.local.fields.get(key).cloned() {
            self.set_input(input, &value)?;
        }
        self.local.inputs.insert(key.into(), input);
        Ok(())
    }
    fn local_player_name(&self, id: u64) -> String {
        self.roster
            .as_ref()
            .and_then(|r| r.players.iter().find(|p| p["id"].as_u64() == Some(id)))
            .and_then(|p| p["name"].as_str())
            .unwrap_or("Oyuncu bu kadroda yok")
            .into()
    }
    fn local_table_row(
        &mut self,
        parent: P,
        cells: &[String],
        widths: &[f32],
        header: bool,
    ) -> Result<()> {
        let row = self.row(parent)?;
        for (index, text) in cells.iter().enumerate() {
            let label = self.label(row, text)?;
            self.ui.number(
                &mut self.runtime,
                label,
                "width",
                widths.get(index).copied().unwrap_or(170.0),
                true,
            )?;
            self.ui
                .number(&mut self.runtime, label, "paddingTop", 7.0, true)?;
            self.ui
                .number(&mut self.runtime, label, "paddingBottom", 7.0, true)?;
        }
        if header {
            self.ui.color(
                &mut self.runtime,
                row,
                "backgroundColor",
                [0.62, 0.28, 0.20],
            )?;
        }
        Ok(())
    }
    fn draw_export_controls(&mut self, content: P) -> Result<()> {
        self.command_button(
            content,
            if self.local.export_open {
                "CSV dışa aktarma seçeneklerini kapat"
            } else {
                "Seçili oyuncu ve alanları CSV indir"
            },
            970,
        )?;
        if let Some(notice) = self.local.export_notice.clone() {
            self.paragraph(content, &notice)?;
        }
        if !self.local.export_open {
            return Ok(());
        }
        self.heading(content, "Kadro CSV seçimi")?;
        self.paragraph(content,"Yalnızca güncel kadroda gözlenen değerler yazılır; bilinmeyenler boş kalır. İndirilenler’e yeni dosya oluşturulur. Oyunda veri değişmez.")?;
        self.command_button(content, "CSV alanlarını yeniden oku", 971)?;
        let options = self.local.export_options.clone();
        if options.is_null() {
            return self.paragraph(content,"CSV alanları henüz hazır değil. Yeniden oku düğmesi yalnız Asistanın alan listesini alır.");
        }
        let columns: Vec<_> = options["columns"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|column| column["private"] != true || self.policy["hiddenInformation"] == true)
            .collect();
        let row = self.row(content)?;
        self.command_button(row, "Görünen genel alanları seç", 974)?;
        self.command_button(row, "Alan seçimini temizle", 975)?;
        self.label(
            row,
            &format!("{} alan seçili", self.local.export_columns.len()),
        )?;
        for (index, column) in columns
            .iter()
            .skip(self.local.export_column_offset)
            .take(8)
            .enumerate()
        {
            let key = column["key"].as_str().unwrap_or("");
            self.command_button(
                content,
                &format!(
                    "{}{}{}",
                    if self
                        .local
                        .export_columns
                        .iter()
                        .any(|selected| selected == key)
                    {
                        "✓ "
                    } else {
                        "○ "
                    },
                    column["label"].as_str().unwrap_or("Alan"),
                    if column["private"] == true {
                        " · gizli bilgiler"
                    } else {
                        ""
                    }
                ),
                980 + index,
            )?;
        }
        let row = self.row(content)?;
        self.command_button(row, "Önceki alanlar", 972)?;
        self.label(
            row,
            &format!(
                "{}–{} / {}",
                if columns.is_empty() {
                    0
                } else {
                    self.local.export_column_offset + 1
                },
                (self.local.export_column_offset + 8).min(columns.len()),
                columns.len()
            ),
        )?;
        self.command_button(row, "Sonraki alanlar", 973)?;
        let target = match self.local.export_target {
            0 => "Güncel kadronun tamamı".into(),
            1 => format!(
                "Seçili oyuncu · {}",
                self.selected
                    .map(|id| self.local_player_name(id))
                    .unwrap_or("Henüz seçilmedi".into())
            ),
            2 => format!(
                "Karşılaştırma seçimi · {} oyuncu",
                self.local.compare_ids.len()
            ),
            _ => "Oyuncu seçimi hazırlanamadı".into(),
        };
        self.command_button(content, &format!("Oyuncular: {target} ›"), 976)?;
        let valid_target = self.export_player_ids().is_ok();
        if !valid_target {
            self.paragraph(content,"Bu seçimde güncel oyuncu yok. Bir oyuncu profili açabilir veya karşılaştırmaya oyuncu ekleyebilirsin.")?;
        }
        let export = self.command_button(content, "Seçili alanlarla CSV indir", 977)?;
        self.ui.enabled(
            &mut self.runtime,
            export,
            valid_target && !self.local.export_columns.is_empty() && self.receiver.is_none(),
        )?;
        self.paragraph(content,"Gizli alanlar yalnız Gizli bilgiler açıkken seçilebilir. Dosyada yalnız seçtiğin sütunlar yer alır; görünen yıldızlar veya metinler başka bir sayısal birime çevrilmez.")
    }
    fn trait_filter_event(&mut self, event: usize) -> Result<()> {
        match event {
            1900 => self.local.trait_filter_open = !self.local.trait_filter_open,
            1901 => self.local.trait_filter_page = self.local.trait_filter_page.saturating_sub(8),
            1902 => {
                let count = PREFERRED_MOVES_UI
                    .iter()
                    .filter(|entry| !entry.hidden || self.policy["hiddenInformation"] == true)
                    .count();
                if self.local.trait_filter_page + 8 < count {
                    self.local.trait_filter_page += 8;
                }
            }
            1903 => {
                if let Some(query) = self.local.query.as_object_mut() {
                    query.remove("preferredMoves");
                }
                self.local.search = Value::Null;
                self.local.offset = 0;
                self.local.saved_running = None;
            }
            2000..=2182 => {
                let index = (event - 2000) / 3;
                let expected = match (event - 2000) % 3 {
                    1 => Some(true),
                    2 => Some(false),
                    _ => None,
                };
                set_trait_filter(
                    &mut self.local.query,
                    index,
                    expected,
                    self.policy["hiddenInformation"] == true,
                )?;
                self.local.search = Value::Null;
                self.local.offset = 0;
                self.local.saved_running = None;
            }
            _ => {}
        }
        Ok(())
    }
    fn draw_trait_filters(&mut self, content: P) -> Result<()> {
        let count = self.local.query["preferredMoves"]
            .as_object()
            .map_or(0, serde_json::Map::len);
        self.heading(content, "Tercih edilen oyuncu hareketleri")?;
        self.command_button(
            content,
            &format!(
                "{} · {count}/16 koşul",
                if self.local.trait_filter_open {
                    "Hareket koşullarını kapat"
                } else {
                    "Hareket koşullarını aç"
                }
            ),
            1900,
        )?;
        if !self.local.trait_filter_open {
            return Ok(());
        }
        self.paragraph(content,"Seçtiğin koşulların tamamı birlikte aranır. Kapalı yalnız gerçekten kapalı gözlenen hareketle eşleşir; Bilinmiyor Açık veya Kapalı sayılmaz. Koşul yok bu hareketi filtrelemez. Değişiklikleri uygulamak için Ara’ya bas.")?;
        if count >= 16 {
            self.paragraph(content,"16 hareket koşulu seçildi. Yeni bir hareket eklemek için önce bir koşulu kaldır; mevcut koşulları değiştirebilir veya silebilirsin.")?;
        }
        let entries: Vec<_> = PREFERRED_MOVES_UI
            .iter()
            .enumerate()
            .filter(|(_, entry)| !entry.hidden || self.policy["hiddenInformation"] == true)
            .collect();
        self.local.trait_filter_page = self
            .local
            .trait_filter_page
            .min(entries.len().saturating_sub(1) / 8 * 8);
        for (index, entry) in entries.iter().skip(self.local.trait_filter_page).take(8) {
            self.paragraph(content, entry.label)?;
            let current = self.local.query["preferredMoves"][entry.key].as_bool();
            let row = self.row(content)?;
            for (mode, label, value) in [
                (0, "Koşul yok", None),
                (1, "Açık", Some(true)),
                (2, "Kapalı", Some(false)),
            ] {
                let text = format!("{}{}", if current == value { "✓ " } else { "" }, label);
                let button = self.command_button(row, &text, 2000 + index * 3 + mode)?;
                let allowed = value.is_none() || current.is_some() || count < 16;
                self.ui.enabled(
                    &mut self.runtime,
                    button,
                    allowed && self.receiver.is_none(),
                )?;
            }
        }
        let row = self.row(content)?;
        self.command_button(row, "Önceki hareketler", 1901)?;
        self.label(
            row,
            &format!(
                "{}–{} / {}",
                self.local.trait_filter_page + 1,
                (self.local.trait_filter_page + 8).min(entries.len()),
                entries.len()
            ),
        )?;
        self.command_button(row, "Sonraki hareketler", 1902)?;
        self.command_button(row, "Hareket koşullarını temizle", 1903)?;
        Ok(())
    }
    fn draw_search(&mut self, content: P) -> Result<()> {
        let saved = self.row(content)?;
        self.command_button(
            saved,
            if self.local.quick_mode {
                "Filtre formu"
            } else {
                "✓ Filtre formu"
            },
            930,
        )?;
        self.command_button(
            saved,
            if self.local.quick_mode {
                "✓ Hızlı arama"
            } else {
                "Hızlı arama"
            },
            931,
        )?;
        self.command_button(saved, "Kayıtlı filtreler", 800)?;
        self.command_button(saved, "Favoriler", 59)?;
        self.paragraph(content, "Arama yalnız Load Game ile doğrulanan kadroda çalışır. Görülmeyen özellikler ve eksik rol verileri bilinmiyor olarak kalır.")?;
        if self.local.quick_mode {
            self.draw_quick_search(content)?;
        } else {
            let row = self.row(content)?;
            self.local_input(row, "search", "Oyuncu adı", 270.0)?;
            self.local_input(row, "minAge", "En az yaş", 110.0)?;
            self.local_input(row, "maxAge", "En fazla yaş", 110.0)?;
            self.local_input(row, "minCondition", "En az kondisyon %", 160.0)?;
            self.local_input(row, "minForm", "En az form (0–10)", 160.0)?;
            let row = self.row(content)?;
            self.command_button(
                row,
                &format!(
                    "Mevki: {} ›",
                    self.local.query["position"].as_str().unwrap_or("Tümü")
                ),
                63,
            )?;
            self.command_button(
                row,
                &format!(
                    "Ayak: {} ›",
                    match self.local.query["foot"].as_str() {
                        Some("left") => "Sol",
                        Some("right") => "Sağ",
                        Some("both") => "İkisi",
                        _ => "Tümü",
                    }
                ),
                64,
            )?;
            self.command_button(
                row,
                if self.local.query["availableOnly"] == true {
                    "Oynayabilir: Evet"
                } else {
                    "Oynayabilir: Tümü"
                },
                68,
            )?;
            let role_id = self.local.query["roleId"].as_str().unwrap_or("");
            let role_name = self.dashboard["roles"]
                .as_array()
                .into_iter()
                .flatten()
                .find(|r| r["id"] == role_id)
                .and_then(|r| r["name"].as_str())
                .unwrap_or("Tüm roller")
                .to_owned();
            let row = self.row(content)?;
            self.command_button(row, &format!("Rol: {role_name} ›"), 65)?;
            self.local_input(row, "minRoleScore", "En az rol uyumu (0–100)", 210.0)?;
            if self.policy["hiddenInformation"] == true {
                self.local_input(row, "minCa", "En az CA (1–200)", 160.0)?;
                self.local_input(row, "minPa", "En az PA (1–200)", 160.0)?;
            }
            self.heading(content, "Özellik sınırları")?;
            let row = self.row(content)?;
            self.command_button(row, "‹", 92)?;
            self.command_button(
                row,
                &format!("{} ›", ui_field_label(self.local.attribute_key())),
                69,
            )?;
            if self.policy["hiddenInformation"] == true {
                self.command_button(
                    row,
                    if self.local.hidden_attribute {
                        "Gizli özellikler"
                    } else {
                        "Görünen özellikler"
                    },
                    70,
                )?;
            }
            self.local_input(row, "attributeMin", "En az (1–20)", 125.0)?;
            self.local_input(row, "attributeMax", "En fazla (1–20)", 125.0)?;
            self.command_button(row, "Sınır ekle", 71)?;
            self.command_button(row, "Sınırları temizle", 72)?;
            let rules = self.local.query["attributes"]
                .as_array()
                .cloned()
                .unwrap_or_default();
            for rule in rules.iter().take(32) {
                self.paragraph(
                    content,
                    &format!(
                        "{}: {} – {}{}",
                        ui_field_label(rule["key"].as_str().unwrap_or("")),
                        display_value(&rule["min"]),
                        display_value(&rule["max"]),
                        if rule["hidden"] == true {
                            " · gizli"
                        } else {
                            ""
                        }
                    ),
                )?;
            }
            self.draw_trait_filters(content)?;
            let row = self.row(content)?;
            let sort = match self.local.query["sort"].as_str().unwrap_or("name") {
                "age" => "Yaş",
                "condition" => "Kondisyon",
                "form" => "Form",
                "role" => "Rol uyumu",
                "ability" => "CA",
                "potential" => "PA",
                _ => "Ad",
            };
            self.command_button(row, &format!("Sıralama: {sort} ›"), 66)?;
            self.command_button(
                row,
                if self.local.query["descending"] == true {
                    "Azalan ↓"
                } else {
                    "Artan ↑"
                },
                67,
            )?;
            if self.local.list.is_some() || !self.local.query["listId"].is_null() {
                self.command_button(
                    row,
                    if self.local.query["listId"].is_null() {
                        "Seçili listeyle sınırla"
                    } else {
                        "Liste filtresini kaldır"
                    },
                    91,
                )?;
            }
            self.command_button(row, "Ara", 61)?;
            self.command_button(row, "Tüm filtreleri sıfırla", 62)?;
        }
        let result = self.local.search.clone();
        if result.is_null() {
            return self.paragraph(
                content,
                "Sonuçları görmek veya filtre değişikliklerini uygulamak için Ara’ya bas.",
            );
        }
        let total = result["total"].as_u64().unwrap_or(0) as usize;
        if let Some(query) = result["query"].as_str() {
            self.paragraph(
                content,
                &format!(
                    "Uygulanan hızlı arama: {}",
                    if query.is_empty() {
                        "Tüm güncel kadro"
                    } else {
                        query
                    }
                ),
            )?;
        }
        self.heading(content, &format!("{total} oyuncu bulundu"))?;
        let row = self.row(content)?;
        self.columns(
            row,
            &[
                "OYUNCU".into(),
                "MEVKİ".into(),
                "YAŞ".into(),
                "CA".into(),
                "PA".into(),
                "KONDİSYON".into(),
            ],
        )?;
        for (index, player) in result["players"]
            .as_array()
            .into_iter()
            .flatten()
            .take(25)
            .enumerate()
        {
            let row = self.row(content)?;
            let values = player_columns(player);
            let open = self.command_button(row, &values[0], 100 + index)?;
            self.ui.enumeration(
                &mut self.runtime,
                open,
                "unityTextAlign",
                "TextAnchor",
                "MiddleLeft",
            )?;
            self.ui
                .number(&mut self.runtime, open, "flexGrow", 1.0, false)?;
            self.ui
                .number(&mut self.runtime, open, "flexBasis", 0.0, true)?;
            for (index, text) in values.iter().enumerate().skip(1) {
                let label = self.label(row, text)?;
                self.ui.number(
                    &mut self.runtime,
                    label,
                    "width",
                    [0.0, 156.0, 54.0, 54.0, 54.0, 108.0][index],
                    true,
                )?;
            }
            if let Some(role) = player["role"].as_object() {
                self.paragraph(
                    content,
                    &format!(
                        "{} · {} / 100 · Veri kapsamı %{}",
                        role.get("roleName")
                            .and_then(Value::as_str)
                            .unwrap_or("Rol"),
                        display_value(&player["role"]["score"]),
                        display_value(&player["role"]["coverage"])
                    ),
                )?;
            }
        }
        let row = self.row(content)?;
        self.command_button(row, "Önceki", 86)?;
        self.label(
            row,
            &format!(
                "{}–{} / {total}",
                if total == 0 { 0 } else { self.local.offset + 1 },
                (self.local.offset + 25).min(total)
            ),
        )?;
        self.command_button(row, "Sonraki", 85)?;
        Ok(())
    }
    fn draw_quick_search(&mut self, content: P) -> Result<()> {
        self.local_input(
            content,
            "quickQuery",
            "Ad, oyuncu kimliği veya arama koşulları · en fazla 512 bayt",
            700.0,
        )?;
        let row = self.row(content)?;
        self.command_button(row, "Hızlı ara", 932)?;
        self.command_button(row, "Rehberi ve geçmişi yenile", 933)?;
        self.paragraph(content,"Geçmişten veya örneklerden seçim yalnızca arama alanını doldurur. Sonuçları güncellemek için Hızlı ara’ya bas.")?;
        let help = self.local.quick_help.clone();
        if !help.is_null() {
            self.heading(content, "Arama rehberi")?;
            for usage in help["usage"].as_array().into_iter().flatten().take(12) {
                if let Some(text) = usage.as_str() {
                    self.paragraph(content, text)?;
                }
            }
            let examples = help["examples"].as_array().cloned().unwrap_or_default();
            for (index, query) in examples.iter().take(8).enumerate() {
                if let Some(query) = query.as_str() {
                    self.command_button(
                        content,
                        &format!("Örnek · {}", brief_query(query)),
                        950 + index,
                    )?;
                }
            }
        }
        self.heading(content, "Bu kadrodaki son aramalar")?;
        let history = self.local.quick_history.clone();
        if let Some(entries) = history["entries"].as_array() {
            if entries.is_empty() {
                self.paragraph(
                    content,
                    "Henüz kayıtlı arama yok. Yalnızca başarıyla çalışmış aramalar burada görünür.",
                )?;
            }
            for (index, entry) in entries
                .iter()
                .skip(self.local.quick_history_offset)
                .take(8)
                .enumerate()
            {
                self.command_button(
                    content,
                    &format!(
                        "{}{}",
                        brief_query(entry["query"].as_str().unwrap_or("")),
                        if entry["private"] == true {
                            " · gizli bilgiler"
                        } else {
                            ""
                        }
                    ),
                    940 + index,
                )?;
            }
            let row = self.row(content)?;
            self.command_button(row, "Önceki aramalar", 935)?;
            self.label(
                row,
                &format!(
                    "{}–{} / {}",
                    if entries.is_empty() {
                        0
                    } else {
                        self.local.quick_history_offset + 1
                    },
                    (self.local.quick_history_offset + 8).min(entries.len()),
                    entries.len()
                ),
            )?;
            self.command_button(row, "Sonraki aramalar", 936)?;
            self.command_button(content, "Görünen arama geçmişini temizle", 934)?;
            self.paragraph(content,"Geçmiş açık kariyere aittir. Gizli bilgiler kapalıyken özel aramalar gösterilmez; temizleme yalnızca şu an görünen geçmişi siler.")?;
        } else {
            self.paragraph(content,"Arama rehberi ve geçmişi hazırlanıyor. Yenile düğmesi yalnızca Asistan kayıtlarını okur.")?;
        }
        Ok(())
    }
    fn draw_shortlists(&mut self, content: P) -> Result<()> {
        self.paragraph(content, "Listeler Asistan’a aittir; oyunun transfer listelerini değiştirmez. Üyeler yalnız doğrulanan kariyer bağlamında tutulur.")?;
        let row = self.row(content)?;
        self.local_input(row, "listName", "Yeni liste adı (1–60 karakter)", 320.0)?;
        self.command_button(row, "Liste oluştur", 80)?;
        self.command_button(row, "Listeleri yenile", 73)?;
        let tabs = self.row(content)?;
        for (index, label) in ["Üyeler", "Adlandır / çoğalt / indir", "JSON’dan yeni liste"]
            .iter()
            .enumerate()
        {
            self.command_button(
                tabs,
                &format!(
                    "{}{}",
                    if self.local.list_tab == index {
                        "✓ "
                    } else {
                        ""
                    },
                    label
                ),
                1200 + index,
            )?;
        }
        self.command_button(
            tabs,
            if self.local.list_tab == 3 {
                "✓ Dosyadan al"
            } else {
                "Dosyadan al"
            },
            1212,
        )?;
        if self.local.list_tab == 3 {
            return self.draw_list_files(content);
        }
        if self.local.list_tab == 2 {
            return self.draw_list_import(content);
        }
        if self.local.lists.is_null() {
            return self.paragraph(
                content,
                "Listeler yükleniyor veya yeniden okunmayı bekliyor.",
            );
        }
        let lists = self.local.lists.as_array().cloned().unwrap_or_default();
        self.paragraph(content, &format!("{} / 20 liste", lists.len()))?;
        if lists.is_empty() {
            return self.paragraph(
                content,
                "İlk listeni yukarıdan oluştur; ardından oyuncu profilinden üye ekleyebilirsin.",
            );
        }
        let row = self.row(content)?;
        self.command_button(row, "‹ Önceki liste", 93)?;
        self.command_button(row, "Sonraki liste ›", 81)?;
        let Some(list) = self.selected_list().cloned() else {
            return Ok(());
        };
        self.heading(content, list["name"].as_str().unwrap_or("Liste"))?;
        if self.local.list_tab == 1 {
            return self.draw_list_manage(content, &list);
        }
        let row = self.row(content)?;
        self.command_button(row, "Bu listedeki kadroyu incele", 82)?;
        if let Some(id) = self.selected {
            let member = self.local.list_membership["playerId"].as_u64() == Some(id)
                && self.local.list_membership["listed"] == true;
            let membership_button = self.command_button(
                row,
                &format!(
                    "{} · {}",
                    self.local_player_name(id),
                    if member {
                        "Listeden çıkar"
                    } else {
                        "Listeye ekle"
                    }
                ),
                83,
            )?;
            self.ui.enabled(
                &mut self.runtime,
                membership_button,
                self.local.list_membership["playerId"].as_u64() == Some(id)
                    && self.local.list_page["listId"] == list["id"],
            )?;
        }
        if list["total"].as_u64() == Some(0) {
            self.command_button(row, "Boş listeyi sil", 84)?;
        }
        let entries = self.local.list_page["entries"]
            .as_array()
            .cloned()
            .unwrap_or_default();
        let total = list["total"].as_u64().unwrap_or(0) as usize;
        self.paragraph(
            content,
            &format!(
                "{} üye. Kullanılabilir üyeleri oyuncu listesinde açabilirsin.",
                total
            ),
        )?;
        if self.local.list_page["listId"] != list["id"] {
            return self.paragraph(
                content,
                "Seçili listenin güncel sayfası okunuyor. Önceki üyeler gösterilmiyor.",
            );
        }
        for (index, entry) in entries.iter().take(25).enumerate() {
            let row = self.row(content)?;
            self.label(
                row,
                &format!(
                    "{} · {}",
                    entry["name"].as_str().unwrap_or("Oyuncu"),
                    if entry["available"] == true {
                        "Güncel kadroda"
                    } else {
                        "Güncel kadroda bulunmuyor"
                    }
                ),
            )?;
            self.command_button(row, "Listeden çıkar", 100 + index)?;
        }
        let row = self.row(content)?;
        self.command_button(row, "Önceki üyeler", 96)?;
        self.label(
            row,
            &format!(
                "{}–{} / {}",
                if total == 0 {
                    0
                } else {
                    self.local.list_offset + 1
                },
                (self.local.list_offset + entries.len()).min(total),
                total
            ),
        )?;
        self.command_button(row, "Sonraki üyeler", 95)?;
        Ok(())
    }
    fn draw_list_manage(&mut self, content: P, list: &Value) -> Result<()> {
        self.paragraph(content,"Seçili Asistan listesinin adını değiştirebilir veya üyeleriyle birlikte ayrı bir kopyasını oluşturabilirsin. Oyun kadrosu ve oyuncu değerleri değişmez.")?;
        self.local_input(
            content,
            "listManageName",
            "Yeni liste adı · 1–60 karakter",
            420.0,
        )?;
        let row = self.row(content)?;
        self.command_button(row, "Seçili listeyi yeniden adlandır", 1203)?;
        self.command_button(row, "Bu adla ayrı liste oluştur", 1204)?;
        self.paragraph(content,"Çoğaltma güncel kadroda bulunmayan kayıtlı referansları da korur; onları güncel oyuncu olarak göstermez. En fazla 20 liste tutulur.")?;
        self.heading(content, "Taşınabilir Asistan JSON’u")?;
        let count = list["total"].as_u64().unwrap_or(0);
        self.paragraph(content,&format!("{count} kayıtlı referans · dosya sınırı: 5.000 üye ve 3 MiB. Büyük dosyalar Dosyadan al sekmesinden önizlenir; yapıştırma alanı 7 KiB/128 üyeyle sınırlıdır."))?;
        let button = self.command_button(content, "Seçili listeyi JSON indir", 1209)?;
        self.ui.enabled(&mut self.runtime, button, count <= 5000)?;
        self.paragraph(content,"Dosya yalnız liste adı, oyuncu kimliği ve kayıtlı adı taşır. Asistanın kendi JSON biçimidir; FM veya başka editörlerin dosya biçimi olduğu varsayılmaz.")?;
        if let Some(notice) = self.local.export_notice.clone() {
            self.paragraph(content, &notice)?;
        }
        Ok(())
    }
    fn draw_list_files(&mut self, content: P) -> Result<()> {
        self.heading(content, "İndirilenler’den Asistan listesi al")?;
        self.paragraph(content,"Asistanın kendi liste JSON dosyaları burada seçilir. En fazla 5.000 referans / 3 MiB; yalnız güncel kadroda kimlik ve adı birlikte eşleşenler yeni listeye alınabilir. Dosya seçmek içeriği otomatik almaz.")?;
        self.command_button(content, "Liste dosyalarını yeniden oku", 1214)?;
        let files = self.local.list_files["files"]
            .as_array()
            .cloned()
            .unwrap_or_default();
        for (index, file) in files
            .iter()
            .skip(self.local.list_file_offset)
            .take(8)
            .enumerate()
        {
            let name = file["fileName"].as_str().unwrap_or("");
            self.command_button(
                content,
                &format!(
                    "{}{} · {} bayt",
                    if self.local.list_file_selected.as_deref() == Some(name) {
                        "✓ "
                    } else {
                        ""
                    },
                    name,
                    file["byteCount"]
                ),
                1220 + index,
            )?;
        }
        if self.local.list_files.is_null() {
            self.paragraph(content,"Dosya listesi henüz okunmadı. Yeniden oku düğmesi yalnız İndirilenler’deki Asistan liste dosyalarını arar.")?;
        } else if files.is_empty() {
            self.paragraph(content,"İndirilenler’de uygun bir Asistan liste JSON’u bulunamadı. Listenin Adlandır / çoğalt / indir sekmesinden bir dosya oluşturabilirsin.")?;
        }
        if self.local.list_files["truncated"] == true {
            self.paragraph(content, "En yeni 100 uygun liste dosyası gösteriliyor.")?;
        }
        let row = self.row(content)?;
        self.command_button(row, "Önceki dosyalar", 1215)?;
        self.command_button(row, "Sonraki dosyalar", 1216)?;
        self.local_input(
            content,
            "listImportName",
            "Oluşturulacak yeni listenin adı",
            420.0,
        )?;
        let preview = self.command_button(content, "Seçili dosyayı yalnız önizle", 1213)?;
        self.ui.enabled(
            &mut self.runtime,
            preview,
            self.local.list_file_selected.is_some(),
        )?;
        self.paragraph(content,"Önizleme 25 referanslık sayfalar ve dosyanın tamamının eşleşme sayılarını gösterir. Dosya içerikleri değişirse oluşturmadan önce yeniden önizleme gerekir; bağlantı ve normal olmayan dosyalar açılmaz.")?;
        self.draw_list_import_preview(content)
    }
    fn draw_list_import(&mut self, content: P) -> Result<()> {
        self.heading(content, "Asistan JSON’undan yeni liste")?;
        self.paragraph(content,"JSON metnini yapıştırıp önizle. Yalnız güncel kadroda oyuncu kimliği ve adı birlikte tam eşleşen referanslar alınabilir. Eşleşmeyenlerden oyuncu üretilmez; mevcut listelerin üzerine yazılmaz.")?;
        self.paragraph(content,"Kendi Asistan liste JSON’u · sürüm 1 · en fazla 128 üye / 7 KiB. Oyuncu özellikleri, gizli değerler, dosya yolları veya oyun bağlantısı bu biçimde kabul edilmez.")?;
        self.local_input(
            content,
            "listImportName",
            "Oluşturulacak yeni listenin adı",
            420.0,
        )?;
        self.local_input(content, "listJson", "Asistan liste JSON metni", 760.0)?;
        let handle = self
            .local
            .inputs
            .get("listJson")
            .copied()
            .ok_or("JSON giriş alanı hazır değil.")?;
        let input = self.runtime.object(handle)?;
        let class = self
            .ui
            .class(&self.runtime, UI_IMAGE, "UnityEngine.UIElements.TextField")?;
        let set = self.ui.method(
            &mut self.runtime,
            class,
            "set_multiline",
            &["System.Boolean"],
            "System.Void",
            false,
        )?;
        let mut multiline = true;
        self.runtime
            .invoke(set, input, &mut [(&mut multiline as *mut bool).cast()])?;
        self.ui
            .number(&mut self.runtime, input, "height", 230.0, true)?;
        let row = self.row(content)?;
        self.command_button(row, "Yalnız eşleşmeleri önizle", 1205)?;
        self.command_button(row, "JSON alanını temizle", 1208)?;
        self.draw_list_import_preview(content)
    }
    fn draw_list_import_preview(&mut self, content: P) -> Result<()> {
        let preview = self.local.list_preview.clone();
        if !self.list_preview_current() {
            return self.paragraph(content,"Henüz güncel bir önizleme yok. Dosya veya JSON değiştiğinde ya da kadro yenilendiğinde yeniden önizlemen gerekir.");
        }
        self.heading(
            content,
            &format!(
                "Dosyadaki liste: {}",
                preview["name"].as_str().unwrap_or("Liste")
            ),
        )?;
        self.paragraph(
            content,
            &format!(
                "{} referans · {} tam eşleşme · {} kadroda yok · {} aynı kimlikte farklı ad",
                preview["total"], preview["matched"], preview["absent"], preview["nameMismatch"]
            ),
        )?;
        for row in preview["items"]
            .as_array()
            .into_iter()
            .flatten()
            .skip(if self.local.list_preview_is_file {
                0
            } else {
                self.local.list_import_offset
            })
            .take(if self.local.list_preview_is_file {
                25
            } else {
                12
            })
        {
            let state = match row["state"].as_str() {
                Some("matched") => "Tam eşleşti · alınabilir",
                Some("absent") => "Güncel kadroda yok · alınmayacak",
                _ => "Oyuncu adı eşleşmiyor · alınmayacak",
            };
            self.paragraph(
                content,
                &format!(
                    "Dosyada: {} (#{}): {state}",
                    row["sourceName"].as_str().unwrap_or(""),
                    row["playerId"]
                ),
            )?;
            if row["state"] == "nameMismatch" {
                self.paragraph(
                    content,
                    &format!(
                        "Güncel kadrodaki ad: {}",
                        row["currentName"].as_str().unwrap_or("Bilinmiyor")
                    ),
                )?;
            }
        }
        let row = self.row(content)?;
        self.command_button(row, "Önceki referanslar", 1210)?;
        self.command_button(row, "Sonraki referanslar", 1211)?;
        if preview["canImport"] == true {
            self.command_button(content,&format!("{}Yalnız tam eşleşen {} üyeyi yeni listeye almayı onaylıyorum; diğerleri alınmayacak.",if self.local.list_matched_confirm {"✓ "}else{"○ "},preview["matched"]),1206)?;
            let button =
                self.command_button(content, "Onaylanan eşleşmelerle yeni liste oluştur", 1207)?;
            self.ui
                .enabled(&mut self.runtime, button, self.local.list_matched_confirm)?;
            self.paragraph(content,"Oluşturmadan hemen önce aynı kadro ve eşleşmeler yeniden doğrulanır. Oyunda veri yazılmaz.")?;
        } else {
            self.paragraph(content,"Tam eşleşme olmadığı için liste oluşturulamaz. Açık kadroda bulunmayan oyuncular için bilgi tamamlanmaz.")?;
        }
        Ok(())
    }
    fn draw_comparison(&mut self, content: P) -> Result<()> {
        self.paragraph(content, "Oyuncu profillerinden iki veya üç isim seç. Rol uyumu Asistan’ın kadro analizi hesabıdır; oyunun verdiği bir not olarak sunulmaz.")?;
        let ids = self.local.compare_ids.clone();
        for (index, id) in ids.iter().enumerate() {
            let row = self.row(content)?;
            self.label(row, &self.local_player_name(*id))?;
            self.command_button(row, "Karşılaştırmadan çıkar", 88 + index)?;
        }
        let row = self.row(content)?;
        self.command_button(row, "Güncel verilerle karşılaştır", 87)?;
        self.command_button(row, "Seçimi temizle", 76)?;
        let details = self
            .local
            .comparison
            .as_array()
            .cloned()
            .unwrap_or_default();
        if details.is_empty() {
            return self.paragraph(content, "Karşılaştırma henüz yüklenmedi. İki veya üç oyuncu seçtikten sonra karşılaştırmayı aç.");
        }
        let mut headers = vec!["ÖZELLİK".into()];
        headers.extend(
            details
                .iter()
                .map(|d| d["player"]["name"].as_str().unwrap_or("Oyuncu").to_owned()),
        );
        self.local_table_row(content, &headers, &[240.0, 220.0, 220.0, 220.0], true)?;
        for (key, title) in [
            ("age", "Yaş"),
            ("condition", "Kondisyon %"),
            ("form", "Form"),
            ("currentAbility", "CA"),
            ("potentialAbility", "PA"),
        ] {
            if matches!(key, "currentAbility" | "potentialAbility")
                && self.policy["hiddenInformation"] != true
            {
                continue;
            }
            let mut cells = vec![title.into()];
            cells.extend(details.iter().map(|d| display_value(&d["player"][key])));
            self.local_table_row(content, &cells, &[240.0, 220.0, 220.0, 220.0], false)?;
        }
        for (group, keys) in [
            ("attributes", ATTRIBUTES),
            ("hiddenAttributes", HIDDEN_ATTRIBUTES),
        ] {
            if group == "hiddenAttributes" && self.policy["hiddenInformation"] != true {
                continue;
            }
            for key in keys {
                let mut cells = vec![ui_field_label(key).into()];
                cells.extend(
                    details
                        .iter()
                        .map(|d| display_value(&d["player"][group][key])),
                );
                self.local_table_row(content, &cells, &[240.0, 220.0, 220.0, 220.0], false)?;
            }
        }
        self.heading(content, "Rol uyumu ve veri kapsamı")?;
        let roles = self.dashboard["roles"]
            .as_array()
            .cloned()
            .unwrap_or_default();
        for role in roles {
            let mut cells = vec![role["name"].as_str().unwrap_or("Rol").into()];
            cells.extend(details.iter().map(|d| {
                d["roles"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .find(|r| r["roleId"] == role["id"])
                    .map(|r| {
                        format!(
                            "{} /100 · %{} kapsam",
                            display_value(&r["score"]),
                            display_value(&r["coverage"])
                        )
                    })
                    .unwrap_or("Mevki için hesaplanmadı".into())
            }));
            self.local_table_row(content, &cells, &[240.0, 220.0, 220.0, 220.0], false)?;
        }
        Ok(())
    }
    fn draw_development(&mut self, content: P) -> Result<()> {
        if let Some(id) = self.selected {
            self.heading(content, &self.local_player_name(id))?;
        }
        self.command_button(content, "Gözlemleri yenile", 77)?;
        let history = if self.local.development_player == self.selected {
            self.local.development.clone()
        } else {
            Value::Null
        };
        if history.is_null() {
            return self.paragraph(content, "Gözlem geçmişi henüz okunmadı.");
        }
        if let Some(message) = history["message"].as_str().filter(|s| !s.is_empty()) {
            self.paragraph(content, message)?;
        }
        let points = history["points"].as_array().cloned().unwrap_or_default();
        if points.is_empty() {
            return Ok(());
        }
        let key = ATTRIBUTES[self.local.history_attribute % ATTRIBUTES.len()];
        self.command_button(
            content,
            &format!("İzlenen özellik: {} ›", ui_field_label(key)),
            78,
        )?;
        self.paragraph(content,&format!("{} gerçek gözlem · son 60 kayıt gösterilir. Bunlar Asistan’ın okuduğu tarihlerdir; aradaki günler için değer üretilmez.",points.len()))?;
        let private = self.policy["hiddenInformation"] == true;
        let mut header = vec!["OYUN TARİHİ".into(), ui_field_label(key).into()];
        if private {
            header.extend(["CA".into(), "PA".into()]);
        }
        self.local_table_row(content, &header, &[180.0, 260.0, 110.0, 110.0], true)?;
        for point in points.iter().rev().take(60) {
            let mut cells = vec![
                point["gameDate"].as_str().unwrap_or("Bilinmiyor").into(),
                display_value(&point["attributes"][key]),
            ];
            if private {
                cells.extend([
                    display_value(&point["currentAbility"]),
                    display_value(&point["potentialAbility"]),
                ]);
            }
            self.local_table_row(content, &cells, &[180.0, 260.0, 110.0, 110.0], false)?;
        }
        Ok(())
    }
    fn draw_help(&mut self, content: P) -> Result<()> {
        for (title, text) in [
            (
                "1 · Kulübünü yükle",
                "Kariyer açıkken Load Game’e bas. Yönettiğin takım ve kadrosu yüklenir. Oyunun başka sekmesine gidip Asistan’a döndüğünde aynı kariyer doğrulanır ve kaldığın sayfa açılır.",
            ),
            (
                "2 · Gözlem veya Editör",
                "Editör kapalıyken kadroyu inceleyebilir, karşılaştırabilir, rapor ve AI desteği alabilirsin. Değer değiştirmek için Editörü; CA/PA, kişilik ve diğer gizli alanlar için ayrıca Gizli bilgileri aç. Editörü kapatmak önceki değişiklikleri geri almaz.",
            ),
            (
                "3 · Değişiklikleri kaydet",
                "Bir alanı seçip oyundaki güncel değeri oku. Yeni değeri önizle; tek alanı kaydet veya taslak sepetine ekleyip Kaydet’e bas. Sonuçlar her alan için ayrı gösterilir. Asistan açık oyunu değiştirir; kariyer dosyasına yazmak için FM’nin kendi Kaydet seçeneğini de kullan.",
            ),
            (
                "4 · Geri alma ve çakışma",
                "Değişiklik geçmişindeki kullanılabilir Geri al düğmesiyle son uygun işlemi geri alabilirsin. Değer veya kariyer sonradan değişmişse üzerine yazılmaz. Yeni durumu oku ve işlemi yeniden hazırla. Sonucu belirsiz kaydetme isteğini tekrar gönderme; mevcut işlemin durumunu izle.",
            ),
            (
                "5 · Güncel görünüm",
                "Bir işlem doğrulanıp görünüm yenilenemediyse eski değerler gizlenir. Görünümü yeniden oku yalnız veri okur; değişikliği tekrar uygulamaz. FM’de başka kariyere geçtiğinde Load Game ile yeni takımı yükle.",
            ),
            (
                "6 · AI ve taktik taslağı",
                "AI Asistan’a kadronla ilgili soru sorabilir, yanıtı durdurabilir veya model seçebilirsin. Taktik dosyası isteyip inceleyebilir, Tactics klasörüne kaydedebilirsin. Dosyayı FM’nin kendi Taktikler ekranından yükle. Diziliş ve roller her iki evrede yeniden üretilebilir; eski oyuncuya özel talimatlar temizlenir.",
            ),
            (
                "7 · Şablonlar ve listeler",
                "Favoriler, listeler ve kayıtlı filtreler oyuncuları takip etmene yardımcı olur. Şablon, kopyalama ve CSV planları önce önizlenir; sepete hazırlanırken her alan oyundan yeniden incelenir. Desteklenmeyen alanlar değiştirilmez.",
            ),
            (
                "8 · Analiz tercihlerin",
                "Analiz ağırlıkları sayfasında rol puanlarının özellik ağırlıklarını ve ilk 11 önerisinin kondisyon etkisini değiştirebilirsin. Bunlar yalnızca Asistanın analizini etkiler; Editör kapalıyken de kullanılabilir.",
            ),
            (
                "9 · Raporları indir",
                "Takım analizi sayfasındaki CSV seçenekleriyle oyuncuları ve sütunları seçebilirsin. Sohbette kayıtlı mesajları JSON olarak indirebilirsin. Listelerim’de liste JSON’unu indirip eşleşmeleri önizleyerek yeni listeye alabilirsin. Dosyalar İndirilenler’e yazılır; gizli alanlar mevcut bilgi tercihine göre korunur.",
            ),
            (
                "10 · Asistan görünümü",
                "Asistan tercihleri sayfasında yazı boyutu, satır aralığı ve yüksek kontrastı seçip Kaydet’e basabilirsin. Bunlar yalnız Asistan görünümünü etkiler; kariyeri yüklemeden de kullanılabilir. Editör ve Gizli bilgiler her kariyer için ayrıca yönetilir.",
            ),
        ] {
            self.heading(content, title)?;
            self.paragraph(content, text)?;
        }
        let row = self.row(content)?;
        self.command_button(row, "Önceki sayfaya dön", 7)?;
        self.command_button(row, "Asistan ana sayfası", 1)?;
        Ok(())
    }
    fn draw_screen(&mut self, content: P) -> Result<()> {
        self.draw_normal_tactic_status(content)?;
        self.staff_pending_banner(content)?;
        if let Some(button) = self.load_button {
            let button = self.runtime.object(button)?;
            self.ui.text(
                &mut self.runtime,
                button,
                if self.receiver_kind == PendingKind::Capture && self.receiver.is_some() {
                    "Kadro okunuyor…"
                } else {
                    "Load Game"
                },
            )?;
            self.ui.enabled(
                &mut self.runtime,
                button,
                self.pending_tactic.is_none()
                    && self.pending_staff.is_none()
                    && self.receiver.is_none()
                    && !self.resume_needed
                    && self.resume_receiver.is_none(),
            )?;
        }
        if self.pending_tactic.is_some() && self.navigation_state.current == Screen::Tactics {
            return Ok(());
        }
        if self.navigation_state.current == Screen::StaffProfile {
            return self.draw_staff_profile(content);
        }
        if let Some(notice) = self.completion_notice.clone() {
            self.paragraph(content, &notice)?;
        }
        if self.navigation_state.current == Screen::Drafts {
            self.screen_heading(content, Screen::Drafts)?;
            return self.draw_cart(content);
        }
        if self.navigation_state.current == Screen::Help {
            self.screen_heading(content, Screen::Help)?;
            return self.draw_help(content);
        }
        if self.navigation_state.current == Screen::Settings {
            self.screen_heading(content, Screen::Settings)?;
            return self.draw_settings(content);
        }
        if !self.context_verified {
            self.heading(content, "Asistan")?;
            return self.paragraph(content, if self.resume_needed || self.resume_receiver.is_some() {
                "Kaldığın yer ve açık kariyer doğrulanıyor…"
            } else {
                "Bağlantı henüz doğrulanmadı. Oyunu öne getirip Asistan’ı yeniden açabilir veya Load Game’e basabilirsin."
            });
        }
        let screen = self.navigation_state.current;
        self.screen_heading(content, screen)?;
        if screen == Screen::Settings {
            return self.draw_settings(content);
        }
        if screen == Screen::Ratings {
            return self.draw_ratings(content);
        }
        if self.ratings.uncertain
            && matches!(
                screen,
                Screen::Player | Screen::Analysis | Screen::Scouting | Screen::Comparison
            )
        {
            self.paragraph(content,"Yerel analiz ayarları kaydediliyor veya son isteğin yanıtı belirsiz. Önceki puanlar gösterilmiyor; güncel ayarları yeniden okuyabilirsin.")?;
            self.command_button(content, "Analiz ayarlarına git", 900)?;
        }
        let Some(roster) = self.roster.clone() else {
            self.paragraph(
                content,
                if self.receiver.is_some() {
                    "İşlemin sonucu ve güncel görünüm bekleniyor. Önceki komut tekrar gönderilmeyecek."
                } else if self.refresh_required {
                    "Önceki değerler güncel bilgi olarak gösterilmiyor. Görünümü yalnızca okuyarak yenileyebilirsin."
                } else {
                    "Kulübünü ve güncel kadronu yüklemek için üstteki Load Game düğmesine bas."
                },
            )?;
            if self.refresh_required
                && self.receiver.is_none()
                && !self.batch_active
                && self.pending_tactic.is_none()
                && self.pending_staff.is_none()
            {
                self.command_button(content, "Görünümü yeniden oku", 18)?;
            }
            return Ok(());
        };
        match screen {
            Screen::Home => self.draw_home(content, &roster)?,
            Screen::Tools => self.draw_tools(content)?,
            Screen::Squad => {
                let header = self.row(content)?;
                self.ui
                    .enumeration(&mut self.runtime, header, "flexWrap", "Wrap", "NoWrap")?;
                self.columns(
                    header,
                    &[
                        "OYUNCU".into(),
                        "MEVKİ".into(),
                        "YAŞ".into(),
                        "CA".into(),
                        "PA".into(),
                        "KONDİSYON".into(),
                    ],
                )?;
                for (i, player) in roster.players.iter().skip(self.offset).take(25).enumerate() {
                    let row = self.row(content)?;
                    self.ui
                        .enumeration(&mut self.runtime, row, "flexWrap", "Wrap", "NoWrap")?;
                    self.ui
                        .number(&mut self.runtime, row, "height", 48.0, true)?;
                    self.ui
                        .number(&mut self.runtime, row, "flexShrink", 0.0, false)?;
                    self.ui.named(
                        &mut self.runtime,
                        row,
                        &format!("FM27AssistantPlayer{}", player["id"]),
                    )?;
                    if i % 2 == 0 {
                        self.ui.color(
                            &mut self.runtime,
                            row,
                            "backgroundColor",
                            [0.62, 0.25, 0.135],
                        )?;
                    }
                    let values = player_columns(player);
                    let open = self.command_button(row, &values[0], 100 + i)?;
                    self.ui.enumeration(
                        &mut self.runtime,
                        open,
                        "unityTextAlign",
                        "TextAnchor",
                        "MiddleLeft",
                    )?;
                    self.ui
                        .number(&mut self.runtime, open, "marginBottom", 0.0, true)?;
                    self.ui
                        .number(&mut self.runtime, open, "flexGrow", 1.0, false)?;
                    self.ui
                        .number(&mut self.runtime, open, "flexBasis", 0.0, true)?;
                    for (j, value) in values.iter().enumerate().skip(1) {
                        let label = self.label(row, value)?;
                        self.ui.number(
                            &mut self.runtime,
                            label,
                            "width",
                            [0.0, 156.0, 54.0, 54.0, 54.0, 108.0][j],
                            true,
                        )?;
                        self.ui
                            .number(&mut self.runtime, label, "flexShrink", 0.0, false)?;
                        self.ui
                            .number(&mut self.runtime, label, "paddingTop", 7.0, true)?;
                    }
                }
                let row = self.row(content)?;
                self.command_button(row, "Önceki sayfa", 13)?;
                self.label(
                    row,
                    &format!(
                        "{}–{} / {}",
                        self.offset + 1,
                        (self.offset + 25).min(roster.players.len()),
                        roster.players.len()
                    ),
                )?;
                self.command_button(row, "Sonraki sayfa", 12)?;
            }
            Screen::Player => {
                let buttons = self.row(content)?;
                self.command_button(buttons, "Oyunda düzenle", 14)?;
                self.command_button(buttons, "Şablon / kopyalama", 500)?;
                let favourite = self.command_button(
                    buttons,
                    if self.local.favourites.is_null() {
                        "Favori durumunu değiştir"
                    } else if self
                        .local
                        .favourites
                        .as_array()
                        .into_iter()
                        .flatten()
                        .any(|row| row["playerId"].as_u64() == self.selected)
                    {
                        "Favoriden çıkar"
                    } else {
                        "Favori yap"
                    },
                    58,
                )?;
                self.ui
                    .enabled(&mut self.runtime, favourite, self.receiver.is_none())?;
                self.command_button(buttons, "Değişiklik geçmişi", 17)?;
                self.command_button(
                    buttons,
                    if self
                        .selected
                        .is_some_and(|id| self.local.compare_ids.contains(&id))
                    {
                        "Karşılaştırmadan çıkar"
                    } else {
                        "Karşılaştırmaya ekle"
                    },
                    74,
                )?;
                let row = self.row(content)?;
                self.command_button(row, "Listelerime ekle / çıkar", 73)?;
                self.command_button(row, "Gözlem ve gelişim", 77)?;
                self.command_button(
                    row,
                    &format!("Karşılaştırmayı aç ({}/3)", self.local.compare_ids.len()),
                    75,
                )?;
                let player = self.detail["detail"]["player"].clone();
                if player.is_null() {
                    return self.paragraph(content, "Oyuncu profili okunuyor…");
                }
                self.heading(content, player["name"].as_str().unwrap_or("Oyuncu"))?;
                let copy = self.row(content)?;
                self.command_button(copy, "Adı kopyala", 97)?;
                self.command_button(copy, "Oyuncu kimliğini kopyala", 98)?;
                self.paragraph(content, &format!("Oyuncu kimliği: {}", player["id"]))?;
                if let Some((uid, revision, notice)) = self.clipboard_notice.clone() {
                    if Some(uid) == self.selected && roster.summary["rosterRevision"] == revision {
                        self.paragraph(content, &notice)?;
                    }
                }
                let values = player_columns(&player);
                self.paragraph(
                    content,
                    &format!(
                        "{}  ·  Yaş {}  ·  Kondisyon {}  ·  CA {} / PA {}",
                        values[1], values[2], values[5], values[3], values[4]
                    ),
                )?;
                if self.policy["editorEnabled"] == true && self.policy["hiddenInformation"] == true
                {
                    let row = self.row(content)?;
                    self.command_button(row, "Haftalık oyuncu maaşı · incele", 297)?;
                    self.command_button(row, "Sözleşme bitiş tarihi · incele", 298)?;
                    self.paragraph(content,"Bu iki alan mevcut oyuncu sözleşmesinden ayrıca okunur. Uygun bir sözleşme ve bağlı takım doğrulanırsa düzenleme açılır.")?;
                }
                for (key, title) in [
                    ("attributes", "Özellikler"),
                    ("hiddenAttributes", "Gizli bilgiler"),
                    ("contract", "Sözleşme"),
                ] {
                    let Some(fields) = player[key].as_object() else {
                        continue;
                    };
                    if fields.is_empty() {
                        continue;
                    }
                    self.heading(content, title)?;
                    for (name, value) in fields.iter().take(64) {
                        let text = format!("{}: {}", ui_field_label(name), display_value(value));
                        if self.policy["editorEnabled"] == true
                            && (!private_edit(name) || self.policy["hiddenInformation"] == true)
                        {
                            if let Some(index) = EDIT_ATTRIBUTES.iter().position(|key| *key == name)
                            {
                                self.command_button(
                                    content,
                                    &format!("{text} · Düzenle"),
                                    200 + index,
                                )?;
                                continue;
                            }
                        }
                        self.paragraph(content, &text)?;
                    }
                }
                self.draw_preferred_moves(content, &player, false)?;
            }
            Screen::Club => {
                self.draw_finance_tabs(content)?;
                if self.finance.active() {
                    return self.draw_finance(content);
                }
                if self.policy["editorEnabled"] == true {
                    let buttons = self.row(content)?;
                    self.command_button(buttons, "Bakiyeyi düzenle", 24)?;
                    self.command_button(buttons, "Transfer bütçesi", 25)?;
                    self.command_button(buttons, "Maaş bütçesi", 26)?;
                }
                self.heading(content, roster.summary["club"].as_str().unwrap_or("Kulüp"))?;
                self.heading(content, "Kulüp profili")?;
                if self.policy["editorEnabled"] == true && self.policy["hiddenInformation"] == true
                {
                    self.paragraph(content,"Yönettiğin kulübün alanları önce oyundan ayrı ayrı okunur. Burada tesislerin sayısal seviyesi düzenlenir; inşaat veya geliştirme takvimi başlatılmaz.")?;
                    for chunk in CLUB_PROFILE_EDIT_FIELDS
                        .iter()
                        .enumerate()
                        .collect::<Vec<_>>()
                        .chunks(3)
                    {
                        let row = self.row(content)?;
                        for (index, field) in chunk {
                            self.command_button(
                                row,
                                &format!("{} · incele", ui_field_label(field)),
                                290 + index,
                            )?;
                        }
                    }
                } else {
                    self.paragraph(content,"Kulüp seviyelerini ve ham itibarını incelemek veya düzenlemek için Editör ve Gizli bilgiler birlikte açık olmalı.")?;
                }
                let finances = self.dashboard["finances"].clone();
                for (key, title) in [
                    ("balanceDisplay", "Bakiye"),
                    ("transferBudgetDisplay", "Transfer bütçesi"),
                    ("totalDebtDisplay", "Toplam borç"),
                    ("remainingWageBudgetDisplay", "Kalan maaş bütçesi"),
                    ("currentWageSpendingDisplay", "Maaş gideri"),
                ] {
                    self.paragraph(
                        content,
                        &format!(
                            "{title}: {}",
                            finances[key].as_str().unwrap_or("Bilinmiyor")
                        ),
                    )?;
                }
            }
            Screen::Analysis => {
                let tabs = self.row(content)?;
                self.command_button(tabs, "Takım analizi", 1500)?;
                self.command_button(tabs, "Gözlem raporları", 1501)?;
                if self.reports.active {
                    return self.draw_reports(content);
                }
                self.draw_export_controls(content)?;
                self.command_button(content, "Analiz ağırlıklarını düzenle", 900)?;
                if !self.ratings_projection_ready {
                    return self.paragraph(content,"Güncel analiz ağırlıklarıyla puanlar yeniden hesaplanıyor. Önceki öneriler gösterilmiyor.");
                }
                self.paragraph(content,"Kadrona göre Rust analizinin ilk 11 önerisi. Bu liste oyundaki taktiği değiştirmez.")?;
                let slots = self.dashboard["analysis"]["slots"]
                    .as_array()
                    .cloned()
                    .unwrap_or_default();
                for slot in slots.iter().take(11) {
                    self.paragraph(
                        content,
                        &format!(
                            "{} · {}",
                            slot["label"].as_str().unwrap_or("Mevki"),
                            slot["player"]["name"]
                                .as_str()
                                .unwrap_or("Uygun oyuncu bilinmiyor")
                        ),
                    )?;
                }
                let insights = self.dashboard["analysis"]["insights"]
                    .as_array()
                    .cloned()
                    .unwrap_or_default();
                for insight in insights.iter().take(16) {
                    self.paragraph(content, insight["detail"].as_str().unwrap_or(""))?;
                }
            }
            Screen::Chat => self.draw_chat(content)?,
            Screen::Settings => self.draw_settings(content)?,
            Screen::Editor => {
                if self.policy["editorEnabled"] != true {
                    return self
                        .paragraph(content, "Editör kapalı. Tercihler ekranından açabilirsin.");
                }
                if self.inspection_field.as_deref().is_some_and(club_edit) {
                    self.heading(content, roster.summary["club"].as_str().unwrap_or("Kulüp"))?;
                    self.paragraph(
                        content,
                        "Kulüp alanı, güncel kadro üzerinden doğrulanan yönettiğin kulübe aittir.",
                    )?;
                } else if let Some(id) = self.selected {
                    if let Some(player) =
                        roster.players.iter().find(|p| p["id"].as_u64() == Some(id))
                    {
                        self.heading(content, player["name"].as_str().unwrap_or("Oyuncu"))?;
                    }
                }
                let fields = self.row(content)?;
                self.command_button(fields, "Kondisyon", 20)?;
                self.command_button(fields, "Boy · incele", 289)?;
                self.command_button(fields, "Maç hazırlığı · incele", 299)?;
                if self.policy["hiddenInformation"] == true {
                    self.command_button(fields, "CA", 21)?;
                    self.command_button(fields, "PA", 22)?;
                    self.command_button(fields, "Yorgunluk · incele", 288)?;
                    self.command_button(fields, "Moral · incele", 263)?;
                }
                self.command_button(fields, "Emeklilik geçmişi", 23)?;
                self.command_button(
                    content,
                    if self.preferred_moves_picker {
                        "Oyuncu hareketleri seçimini kapat"
                    } else {
                        "Tercih edilen oyuncu hareketlerini incele"
                    },
                    1770,
                )?;
                if self.preferred_moves_picker {
                    self.draw_preferred_moves(
                        content,
                        &self.detail["detail"]["player"].clone(),
                        true,
                    )?;
                }
                if self.policy["hiddenInformation"] == true {
                    let row = self.row(content)?;
                    self.command_button(row, "Haftalık oyuncu maaşı", 297)?;
                    self.command_button(row, "Sözleşme bitiş tarihi", 298)?;
                }
                self.command_button(
                    content,
                    if self.attribute_picker {
                        "Özellik seçimini kapat"
                    } else {
                        "Oyuncu özelliği seç · 1–20"
                    },
                    198,
                )?;
                if self.attribute_picker {
                    for (title, start, end) in [
                        ("Teknik, zihinsel, fiziksel ve kalecilik", 0, 49),
                        ("Gizli oyuncu özellikleri", 49, 62),
                    ] {
                        if start == 49 && self.policy["hiddenInformation"] != true {
                            continue;
                        }
                        self.heading(content, title)?;
                        for chunk in (start..end).collect::<Vec<_>>().chunks(4) {
                            let row = self.row(content)?;
                            for index in chunk {
                                self.command_button(
                                    row,
                                    ui_field_label(EDIT_ATTRIBUTES[*index]),
                                    200 + *index,
                                )?;
                            }
                        }
                    }
                    self.paragraph(content,"Seçtiğin alan önce oyundan okunur. Yalnız doğrulanmış 1–20 değerler için düzenleme hazırlanır; bilinmeyen veya ölçekli değerler değiştirilmez.")?;
                }

                self.command_button(
                    content,
                    if self.position_picker {
                        "Pozisyon incelemesini kapat"
                    } else {
                        "Pozisyon yatkınlıklarını incele"
                    },
                    269,
                )?;
                if self.position_picker {
                    self.paragraph(content,"Her yatkınlık seçildiğinde oyundan ayrıca okunur. Tüm alanlar yazılabilir değildir; yalnız güvenli tek alan işlemi doğrulanırsa kaydetme açılır.")?;
                    for chunk in POSITION_EDIT_FIELDS
                        .iter()
                        .enumerate()
                        .collect::<Vec<_>>()
                        .chunks(3)
                    {
                        let row = self.row(content)?;
                        for (index, key) in chunk {
                            self.command_button(
                                row,
                                &format!("{} · incele", ui_field_label(key)),
                                270 + index,
                            )?;
                        }
                    }
                }
                if self.policy["hiddenInformation"] == true {
                    self.command_button(
                        content,
                        if self.reputation_picker {
                            "Ham itibar incelemesini kapat"
                        } else {
                            "Ham itibar puanlarını incele"
                        },
                        287,
                    )?;
                    if self.reputation_picker {
                        self.paragraph(content,"Bu alanlar oyundan ayrıca okunan 0–10000 ham puanlardır. Görünen yıldızlardan sayı üretilmez; kaydetme ancak native inceleme izin verirse açılır.")?;
                        let row = self.row(content)?;
                        for (index, key) in REPUTATION_EDIT_FIELDS.iter().enumerate() {
                            self.command_button(row, ui_field_label(key), 284 + index)?;
                        }
                    }
                }
                self.paragraph(content,"Alanı seçince mevcut değer oyundan yeniden okunur. Kaydet açık oyuna uygular; kariyer dosyası için FM’den ayrıca kaydet.")?;
                let inspection = self.inspection.clone();
                if !inspection.is_null() {
                    let date_minimum = inspection["minimumCalendarDate"]
                        .as_str()
                        .filter(|date| valid_calendar_date(date));
                    let writable = inspection["canEdit"] == true
                        && (inspection["unit"] != "calendarDate" || date_minimum.is_some());
                    if inspection["unit"] == "calendarDate" {
                        if let Some(minimum) = date_minimum {
                            self.paragraph(content,&format!("En erken yeni bitiş tarihi: {minimum}. Oyun tarihi ve mevcut sözleşmenin başlangıcı dikkate alınır; her kaydetmede tekrar doğrulanır."))?;
                        } else {
                            self.paragraph(content,"Sözleşme için geçerli en erken tarih doğrulanamadı. Alanı yeniden incele; kaydetme kapalı.")?;
                        }
                    }
                    if CONTRACT_EDIT_FIELDS.contains(&inspection["field"].as_str().unwrap_or(""))
                        && inspection["canEdit"] != true
                    {
                        self.paragraph(content,"Bu oyuncunun mevcut sözleşmesi güvenli düzenleme için doğrulanamadı. Başlangıç tarihi, işveren ve bağlı sözleşme bilgileri değiştirilmez.")?;
                    }
                    if inspection["unit"] == "facilityLevel" && inspection["canEdit"] != true {
                        self.paragraph(content,"Kulüp seviyesi varsayılan veya düzenlemeye uygun değil. Güvenli değiştirme ve geri alma için mevcut değer 1–20 aralığında doğrulanmalı.")?;
                    }
                    if inspection["unit"] == "centimetres" && inspection["canEdit"] != true {
                        self.paragraph(content,"Boy değeri güvenli düzenleme aralığında doğrulanamadı. Sıfır, boyun henüz belirlenmediğini gösterir ve bilinmiyor olarak korunur.")?;
                    }
                    if inspection["unit"] == "fatigue" && inspection["canEdit"] != true {
                        self.paragraph(content,"Bu oyuncu için yorgunluk düzenlemesi açılamadı. Oyunun zorunlu tuttuğu durumlar değiştirilmez.")?;
                    }
                    if inspection["unit"] == "reputation" && inspection["canEdit"] != true {
                        self.paragraph(content,"Bu hedef için ham itibar düzenlemesi açılamadı; mevcut gözlem korunuyor.")?;
                    }
                    if inspection["unit"] == "positionProficiency" && inspection["canEdit"] != true
                    {
                        self.paragraph(content,"Bu değişiklik başka pozisyonları da etkilediği için tek alan olarak düzenlenemiyor.")?;
                    }
                    self.paragraph(
                        content,
                        &format!(
                            "{} · Mevcut değer: {} · Birim: {}",
                            ui_field_label(inspection["field"].as_str().unwrap_or("Alan")),
                            display_edit_scalar(
                                inspection["unit"].as_str().unwrap_or(""),
                                &inspection["value"]
                            ),
                            crate::workspace::unit_label(
                                inspection["unit"].as_str().unwrap_or("Bilinmiyor")
                            )
                        ),
                    )?;
                    self.paragraph(
                        content,
                        if inspection["unit"] == "boolean" {
                            "Yeni değer: açık veya kapalı"
                        } else if inspection["unit"]=="sharpnessPercent" {
                            "Yeni maç hazırlığı: 1–100 arasında yüzde. Kondisyondan ayrı bir alandır; mevcut 0 düzenlenmez."
                        } else if inspection["unit"]=="moraleLevel" {
                            "Yeni ham moral seviyesi: 1–20 arasında tam sayı. Mevcut 0 düzenlenemez; yüzde veya duygu etiketi üretilmez."
                        } else if inspection["unit"]=="calendarDate" {
                            "Yeni bitiş tarihi: YYYY-MM-DD biçiminde (ör. 2030-06-30). Yalnızca tarih değişir; sözleşmenin kayıtlı saat bilgisi korunur."
                        } else if inspection["field"]=="playerWeeklyWage" {
                            "Yeni oyuncu maaşı: haftalık 1–1.000.000 GBP arasında tam sayı. Oyundaki para birimi ve dönem gösteriminden bağımsız bu düzenleme birimini kullan."
                        } else if inspection["unit"] == "facilityLevel" {
                            "Yeni kulüp seviyesi: 1–20. Varsayılan −1/0 değerler yazılmaz. Kaydetme ancak güncel oyun incelemesi izin verirse açılır."
                        } else if inspection["unit"] == "fatigue" {
                            "Yeni yorgunluk: −500–1000 arasında işaretli tam sayı. 0 geçerlidir; kondisyon yüzdesinden ayrı bir alandır."
                        } else if inspection["unit"] == "centimetres" {
                            "Yeni boy: 150–212 cm arasında tam sayı. Bilinmeyen boy değerine sayı atanmaz."
                        } else if inspection["unit"]=="reputation" {
                            "Yeni ham puan 1–10000 olmalı. Gözlenen 0 korunur; 0 değeri yazılmaz."
                        } else if inspection["unit"] == "positionProficiency" {
                            "Yeni değer 1–20 olmalı. Gözlenen 0 biliniyor olarak korunur; 0 yazma ve güvenli olmayan bağlı değişiklikler kapalıdır."
                        } else if inspection["unit"] == "attribute" {
                            "Yeni değer: 1–20 arasında tam sayı. Alan oyundan yeniden doğrulanacak."
                        } else {
                            "Yeni değer: tam sayı. Para GBP; maaş bütçesi GBP / hafta."
                        },
                    )?;
                    let input = self.input(content, "FM27AssistantEditInput")?;
                    self.edit_input = Some(input);
                    self.edit_input_key = inspection.clone();
                    if let Some((key, text)) = self.edit_draft.clone() {
                        if key == inspection {
                            self.set_input(input, &text)?;
                        }
                    }
                    if inspection["unit"] == "boolean" {
                        let row = self.row(content)?;
                        let off = self.command_button(row, "Kapalı değerini seç", 1870)?;
                        let on = self.command_button(row, "Açık değerini seç", 1871)?;
                        self.ui.enabled(&mut self.runtime, off, writable)?;
                        self.ui.enabled(&mut self.runtime, on, writable)?;
                    }
                    let add = self.command_button(content, "Taslağa ekle", 27)?;
                    self.ui
                        .enabled(&mut self.runtime, add, writable && !self.batch_active)?;
                    let save = self.command_button(content, "Yalnız bu alanı kaydet", 15)?;
                    self.ui.enabled(&mut self.runtime, save, writable)?;
                }
                self.command_button(
                    content,
                    &format!("Taslaklara git ({})", self.drafts.len()),
                    28,
                )?;
                self.render_receipt(content)?;
                if self.undo_available() {
                    self.command_button(content, "Son işlemi geri al", 16)?;
                }
            }
            Screen::History => {
                self.paragraph(content,"Seçilen oyuncunun işlem geçmişi. Geri alma açık oyunu değiştirir; kariyer dosyası için yeniden kaydet.")?;
                self.render_receipt(content)?;
                if self.undo_available() {
                    self.command_button(content, "Son işlemi geri al", 16)?;
                }
                let entries = self.journal.as_array().cloned().unwrap_or_default();
                for entry in entries.iter().take(100) {
                    self.paragraph(
                        content,
                        &format!(
                            "{} · {} · {}",
                            ui_field_label(entry["request"]["field"].as_str().unwrap_or("Alan")),
                            match entry["direction"].as_str() {
                                Some("apply") => "Uygulama",
                                Some("undo") => "Geri alma",
                                _ => "İşlem",
                            },
                            match entry["state"].as_str() {
                                Some("confirmed") => "Doğrulandı",
                                Some("pending") => "Bekliyor",
                                Some("indeterminate") => "Sonuç belirsiz",
                                Some("undone") => "Geri alındı",
                                Some("rejected") => "Reddedildi",
                                _ => "Sonuç bilinmiyor",
                            }
                        ),
                    )?;
                }
            }
            Screen::Drafts => self.draw_cart(content)?,
            Screen::Staff => self.draw_staff(content)?,
            Screen::StaffProfile => self.draw_staff_profile(content)?,
            Screen::Scouting => self.draw_search(content)?,
            Screen::Shortlists => self.draw_shortlists(content)?,
            Screen::Comparison => self.draw_comparison(content)?,
            Screen::Development => self.draw_development(content)?,
            Screen::Tactics => self.draw_tactics(content)?,
            Screen::Templates => self.draw_templates(content)?,
            Screen::Favourites => self.draw_favourites(content)?,
            Screen::Filters => self.draw_saved_filters(content)?,
            Screen::Help => self.draw_help(content)?,
            Screen::Ratings => self.draw_ratings(content)?,
        }
        Ok(())
    }
    fn hosts(&mut self) -> Result<(P, Vec<P>)> {
        let r = &mut self.runtime;
        let doc = self
            .ui
            .class(r, UI_IMAGE, "UnityEngine.UIElements.UIDocument")?;
        let resources = self
            .ui
            .class(r, "UnityEngine.CoreModule.dll", "UnityEngine.Resources")?;
        let find = self.ui.method(
            r,
            resources,
            "FindObjectsOfTypeAll",
            &["System.Type"],
            "UnityEngine.Object[]",
            true,
        )?;
        let root = self
            .ui
            .method(r, doc, "get_rootVisualElement", &[], ELEMENT, false)?;
        let kind = r.type_object(doc)?;
        let documents = r.invoke(find, ptr::null_mut(), &mut [kind])?;
        let handle = r.retain(documents)?;
        let result = (|| {
            let button_class = self
                .ui
                .class(r, UI_IMAGE, "UnityEngine.UIElements.Button")?;
            let mut pending = Vec::new();
            for doc in r.object_array(documents, 128)? {
                let root = r.invoke(root, doc, &mut [])?;
                if !root.is_null() && self.ui.attached(r, root)? {
                    pending.push((root, 0usize, false, false));
                }
            }
            let mut seen = HashSet::new();
            let mut body = None;
            let mut navigation = Vec::new();
            let mut groups = 0;
            while let Some((element, depth, main, navigation_branch)) = pending.pop() {
                if !seen.insert(element as usize) {
                    continue;
                }
                if depth > 64 || seen.len() > 32_768 {
                    return Err("Game UI search exceeds bounds".into());
                }
                let name = self.ui.name(r, element)?;
                let main = main || name == "MainUIDocument-container";
                let navigation_branch = navigation_branch || name == "ManagingClubButtons";
                if name == "ManagingClubButtons" {
                    groups += 1;
                }
                if main && name == "MenuBody" && body.replace(element).is_some() {
                    return Err("Game content host is ambiguous".into());
                }
                if navigation_branch
                    && name != "FM27AssistantNavigationButton"
                    && r.derives_from(element, button_class)?
                {
                    navigation.push(element);
                }
                if should_descend_host_element(main, &name, navigation_branch) {
                    for child in self.ui.children(r, element)? {
                        pending.push((child, depth + 1, main, navigation_branch));
                    }
                }
            }
            if groups != 1 || navigation.is_empty() || navigation.len() > 32 {
                return Err("Club navigation is not ready".into());
            }
            Ok((
                body.ok_or("Oyunun ana içerik alanı henüz hazır değil.")?,
                navigation,
            ))
        })();
        let _ = r.release(handle);
        result
    }
    fn open(&mut self) -> Result<()> {
        if self.page.is_some() {
            return Ok(());
        }
        let (body, navigation) = self.hosts()?;
        let children = self.ui.children(&mut self.runtime, body)?;
        if children.len() != 1
            || self
                .runtime
                .class_name(self.runtime.object_class(children[0]))
                != "SI.Bindable.Panel"
        {
            return Err("Oyun ekranının yüklenmesini bekleyip Asistan’ı yeniden aç.".into());
        }
        self.body = Some(self.keep(body)?);
        let result = (|| {
            let page = self.create(ELEMENT, None)?;
            self.page = Some(self.keep(page)?);
            self.ui.named(&mut self.runtime, page, PAGE_NAME)?;
            self.ui
                .enumeration(&mut self.runtime, page, "position", "Position", "Absolute")?;
            for prop in ["left", "right", "top", "bottom"] {
                self.ui.number(&mut self.runtime, page, prop, 0.0, true)?;
            }
            self.ui
                .number(&mut self.runtime, page, "fontSize", 14.0, true)?;
            self.build_workspace(page)?;
            let action = self.runtime.object(self.close_action)?;
            for button in navigation {
                let handle = self.keep(button)?;
                self.ui
                    .click_handler(&mut self.runtime, button, action, true)?;
                self.navigation.push(handle);
            }
            let display_type =
                "UnityEngine.UIElements.StyleEnum<UnityEngine.UIElements.DisplayStyle>";
            for child in children {
                let display =
                    self.ui
                        .get_style(&mut self.runtime, child, "display", display_type)?;
                let display = self.keep(display)?;
                let none = self.ui.enum_value(
                    &mut self.runtime,
                    child,
                    "display",
                    "DisplayStyle",
                    "None",
                )?;
                let none_handle = self.keep(none)?;
                let child_handle = self.keep(child)?;
                // Register restoration before any mutation that can fail.
                self.hidden.push(Hidden {
                    element: child_handle,
                    display,
                    owned_display: none_handle,
                });
                self.ui
                    .set_style(&mut self.runtime, child, "display", display_type, none)?;
            }
            self.ui.add(&mut self.runtime, body, page)?;
            if !self.exclusive_input_owned {
                if let Ok(true) = self.runtime.try_begin_exclusive_input() {
                    self.exclusive_input_owned = true;
                }
            }
            self.opens += 1;
            self.stage = "open".into();
            self.error = None;
            self.context_verified = false;
            self.resume_needed = true;
            self.resume_receiver = None;
            self.title("Asistan")?;
            self.message("Kaldığın yer ve açık kariyer doğrulanıyor…")?;
            self.render_screen()?;
            Ok(())
        })();
        if result.is_err() {
            let _ = self.close();
        }
        result
    }
    fn columns(&mut self, row: P, values: &[String; 6]) -> Result<()> {
        for (index, text) in values.iter().enumerate() {
            let label = self.label(row, text)?;
            self.ui
                .number(&mut self.runtime, label, "paddingLeft", 12.0, true)?;
            self.ui
                .number(&mut self.runtime, label, "paddingTop", 7.0, true)?;
            if index == 0 {
                self.ui
                    .number(&mut self.runtime, label, "flexGrow", 1.0, false)?;
                self.ui
                    .number(&mut self.runtime, label, "flexBasis", 0.0, true)?;
            } else {
                let width = [0.0, 156.0, 54.0, 54.0, 54.0, 108.0][index];
                self.ui
                    .number(&mut self.runtime, label, "width", width, true)?;
                self.ui
                    .number(&mut self.runtime, label, "flexShrink", 0.0, false)?;
            }
        }
        Ok(())
    }
    fn message(&mut self, text: &str) -> Result<()> {
        if let Some(handle) = self.message {
            let object = self.runtime.object(handle)?;
            self.ui.text(&mut self.runtime, object, text)?;
        }
        Ok(())
    }
    fn title(&mut self, text: &str) -> Result<()> {
        if let Some(handle) = self.title {
            let object = self.runtime.object(handle)?;
            self.ui.text(&mut self.runtime, object, text)?;
        }
        Ok(())
    }
    fn clear_rows(&mut self) -> Result<()> {
        self.staff.input = None;
        self.reports.input = None;
        self.appearance.widgets = AppearanceWidgets::default();
        self.clear_ai_widgets();
        if let Some(rows) = self.rows {
            let rows = self.runtime.object(rows)?;
            self.ui.element(
                &mut self.runtime,
                rows,
                "Clear",
                &[],
                "System.Void",
                &mut [],
            )?;
        }
        for handle in self.row_handles.drain(..) {
            self.ui.forget_owned(handle);
            let _ = self.runtime.release(handle);
        }
        Ok(())
    }
    fn render_receipt(&mut self, content: P) -> Result<()> {
        let receipt = self.last_receipt.clone();
        if receipt.is_null() {
            return Ok(());
        }
        let request = &receipt["request"];
        if self.selected != receipt_uid(&receipt)
            || self
                .roster
                .as_ref()
                .and_then(|r| r.summary["rosterRevision"].as_str())
                != receipt_projection_revision(&receipt)
        {
            return Ok(());
        }
        let field = receipt_field(&receipt).unwrap_or("");
        let private = private_edit(field);
        if receipt["redacted"] == true || (private && self.policy["hiddenInformation"] != true) {
            return self.paragraph(
                content,
                "Son işlem doğrulandı. Gizli değerler gösterilmiyor.",
            );
        }
        self.paragraph(
            content,
            &format!(
                "Doğrulandı · {}: {} → {} ({})",
                ui_field_label(field),
                display_value(&request["expectedBefore"]["value"]),
                display_value(&request["requestedAfter"]["value"]),
                crate::workspace::unit_label(
                    request["requestedAfter"]["unit"].as_str().unwrap_or("")
                )
            ),
        )
    }
    // Exact pinned metadata: ScrollView.get_verticalScroller (39576),
    // Scroller.get_value/set_value/get_highValue (39507/39508/39511).
    fn vertical_scroller(&mut self) -> Result<Option<P>> {
        let Some(handle) = self.scroll else {
            return Ok(None);
        };
        let scroll = self.runtime.object(handle)?;
        let class = self
            .ui
            .class(&self.runtime, UI_IMAGE, "UnityEngine.UIElements.ScrollView")?;
        let get = self.ui.method(
            &mut self.runtime,
            class,
            "get_verticalScroller",
            &[],
            "UnityEngine.UIElements.Scroller",
            false,
        )?;
        Ok(Some(self.runtime.invoke(get, scroll, &mut [])?))
    }
    fn scroller_value(&mut self, scroller: P, getter: &str) -> Result<f32> {
        let class = self
            .ui
            .class(&self.runtime, UI_IMAGE, "UnityEngine.UIElements.Scroller")?;
        let get = self.ui.method(
            &mut self.runtime,
            class,
            getter,
            &[],
            "System.Single",
            false,
        )?;
        let value = self.runtime.invoke(get, scroller, &mut [])?;
        self.runtime
            .value(value)
            .as_f64()
            .filter(|value| value.is_finite() && value.abs() <= 10_000_000.0)
            .map(|value| value.max(0.0) as f32)
            .ok_or("Kaydırma konumu okunamadı.".into())
    }
    fn save_scroll(&mut self) -> Result<()> {
        // Never overwrite a retained position with the validation placeholder.
        if self.context_verified {
            if let Some(scroller) = self.vertical_scroller()? {
                if let Ok(value) = self.scroller_value(scroller, "get_value") {
                    self.saved_scroll = value;
                }
            }
        }
        Ok(())
    }
    fn restore_scroll(&mut self) -> Result<()> {
        if !self.context_verified || self.page.is_none() || self.restore_scroll_frames == 0 {
            return Ok(());
        }
        self.restore_scroll_frames -= 1;
        let Some(scroller) = self.vertical_scroller()? else {
            return Ok(());
        };
        let Ok(high) = self.scroller_value(scroller, "get_highValue") else {
            self.restore_scroll_frames = 0;
            return Ok(());
        };
        // UI Toolkit computes layout on its next frame. Wait for the restored
        // content to acquire its range instead of clamping to an empty shell.
        if high + 0.5 < self.saved_scroll && self.restore_scroll_frames > 0 {
            return Ok(());
        }
        let class = self
            .ui
            .class(&self.runtime, UI_IMAGE, "UnityEngine.UIElements.Scroller")?;
        let set = self.ui.method(
            &mut self.runtime,
            class,
            "set_value",
            &["System.Single"],
            "System.Void",
            false,
        )?;
        let mut value = self.saved_scroll.min(high);
        self.runtime
            .invoke(set, scroller, &mut [(&mut value as *mut f32).cast()])?;
        self.restore_scroll_frames = 0;
        Ok(())
    }
    fn close(&mut self) -> Result<()> {
        if self.exclusive_input_owned {
            self.exclusive_input_owned = false;
            let _ = self.runtime.end_exclusive_input();
        }
        // Detaching our widgets is navigation, not an instruction to forget a
        // verified workspace. Values stay private until resumeWorkspace proves
        // the same authenticated game world on the next opening.
        let mut error = self.save_drafts().and_then(|_| self.save_scroll()).err();
        if let Some(handle) = self.page {
            if let Ok(page) = self.runtime.object(handle) {
                if let Err(e) = self.ui.remove(&mut self.runtime, page) {
                    error = Some(e);
                }
            }
        }
        let action = self.runtime.object(self.close_action)?;
        for handle in self.navigation.drain(..) {
            if let Ok(button) = self.runtime.object(handle) {
                if let Err(e) = self
                    .ui
                    .click_handler(&mut self.runtime, button, action, false)
                {
                    error = Some(e);
                }
            }
        }
        for hidden in self.hidden.drain(..) {
            let restore = (|| {
                let element = self.runtime.object(hidden.element)?;
                let kind = "UnityEngine.UIElements.StyleEnum<UnityEngine.UIElements.DisplayStyle>";
                let current = self
                    .ui
                    .get_style(&mut self.runtime, element, "display", kind)?;
                let owned = self.runtime.object(hidden.owned_display)?;
                if self.ui.equal(&mut self.runtime, current, owned)? {
                    let original = self.runtime.object(hidden.display)?;
                    self.ui
                        .set_style(&mut self.runtime, element, "display", kind, original)?;
                }
                Ok(())
            })();
            if let Err(e) = restore {
                error = Some(e);
            }
        }
        self.clear_ai_widgets();
        self.appearance.widgets = AppearanceWidgets::default();
        for handle in self.row_handles.drain(..).chain(self.handles.drain(..)) {
            self.ui.forget_owned(handle);
            let _ = self.runtime.release(handle);
        }
        self.body = None;
        self.page = None;
        self.title = None;
        self.chrome_context = None;
        self.chrome_policy = None;
        self.rail_buttons.clear();
        self.message = None;
        self.rows = None;
        self.scroll = None;
        self.restore_scroll_frames = 0;
        self.load_button = None;
        // A sent mutation/capture retains its one definitive receiver. Reads
        // may finish normally in the host, but cannot repopulate detached UI.
        if self.receiver_kind == PendingKind::Read {
            self.receiver = None;
            self.finance.cancel_read();
        }
        self.policy_receiver = None;
        self.ai.poll_receiver = None;
        self.resume_receiver = None;
        self.resume_started = None;
        self.resume_needed = false;
        self.context_verified = false;
        self.chat_input = None;
        self.edit_input = None;
        self.staff.input = None;
        self.local.inputs.clear();
        self.tactics.input = None;
        self.templates.inputs.clear();
        self.templates.csv_input = None;
        self.ratings.inputs.clear();
        self.reports.input = None;
        if let Some(stage) = self.templates.staging.as_mut() {
            stage.active = false;
            stage.message = Some(
                "Sayfa kapandı. Sepete eklenenler korundu; kalanları yeniden inceleyebilirsin."
                    .into(),
            );
        }
        EVENT.store(0, Ordering::Release);
        LOAD.store(false, Ordering::Release);
        self.stage = "closed".into();
        match error {
            Some(e) => Err(e),
            None => Ok(()),
        }
    }
    fn current(&mut self) -> Result<bool> {
        let (Some(body), Some(page)) = (self.body, self.page) else {
            return Ok(false);
        };
        let body = self.runtime.object(body)?;
        let page = self.runtime.object(page)?;
        if !self.ui.attached(&mut self.runtime, body)?
            || !self.ui.attached(&mut self.runtime, page)?
        {
            return Ok(false);
        }
        let children = self.ui.children(&mut self.runtime, body)?;
        let mut expected = vec![page];
        for hidden in &self.hidden {
            expected.push(self.runtime.object(hidden.element)?);
        }
        Ok(children.len() == expected.len()
            && expected.iter().all(|object| children.contains(object)))
    }
    fn begin_resume(&mut self, config: &Config) -> Result<()> {
        let path = config.bridge.clone();
        let (sender, receiver) = mpsc::sync_channel(1);
        std::thread::Builder::new()
            .name("fm27-workspace-resume".into())
            .spawn(move || {
                let observed = Instant::now();
                let result = crate::overlay::bridge_bound(&path, "resumeWorkspace", Value::Null)
                    .and_then(|(mut value, instance)| {
                        value["workspacePolicy"]
                            .as_object_mut()
                            .ok_or("Asistan oturumu doğrulanamadı.")?
                            .insert("hostInstance".into(), json!(instance));
                        Ok((value, observed))
                    });
                let _ = sender.send(result);
            })
            .map_err(|_| "Asistan oturumu doğrulanamadı.")?;
        self.resume_receiver = Some(receiver);
        self.resume_started = Some(Instant::now());
        self.resume_needed = false;
        self.stage = "resuming".into();
        EVENT.store(0, Ordering::Release);
        LOAD.store(false, Ordering::Release);
        if let Some(button) = self.load_button {
            let button = self.runtime.object(button)?;
            self.ui.enabled(&mut self.runtime, button, false)?;
        }
        Ok(())
    }
    fn finish_resume(&mut self, value: Value, observed: Instant) -> Result<()> {
        if policy_observation(
            &self.policy_authority,
            self.policy_observed,
            &value["workspacePolicy"],
            observed,
        ) == PolicyObservation::Stale
        {
            return Err("Asistan oturumunun daha yeni durumu var. Ekranı yeniden aç.".into());
        }
        self.observe_policy(value["workspacePolicy"].clone(), observed)?;
        if self.policy.is_null() {
            self.context_verified = false;
            self.resume_needed = self.page.is_some();
            return self.render_screen();
        }
        let decision = resume_decision(
            &value,
            self.roster.as_ref().map(|r| &r.summary),
            &self.policy,
        )?;
        match decision {
            ResumeDecision::Restore => {
                self.observe_policy(value["workspacePolicy"].clone(), observed)?;
                self.context_verified = true;
                self.resumes += 1;
                self.restore_scroll_frames = 30;
                self.stage = "resumed".into();
                self.error = None;
                let club = self
                    .roster
                    .as_ref()
                    .and_then(|r| r.summary["club"].as_str())
                    .unwrap_or("Asistan")
                    .to_owned();
                self.title(&club)?;
                self.message(
                    "Kaldığın yer korundu. Yeni veri okumak için Load Game’i kullanabilirsin.",
                )?;
            }
            ResumeDecision::Reproject => {
                self.context_verified = true;
                self.observe_policy(value["workspacePolicy"].clone(), observed)?;
                self.refresh_projection = true;
                self.stage = "reprojecting".into();
                self.message("Bilgi tercihlerin güncellendi; mevcut kadro görünümü hazırlanıyor…")?;
            }
            ResumeDecision::Changed => {
                self.discard_projection();
                self.selected = None;
                self.offset = 0;
                self.saved_scroll = 0.0;
                self.restore_scroll_frames = 0;
                self.last_operation = None;
                self.navigation_state.home();
                self.refresh_projection = false;
                self.policy = value["workspacePolicy"].clone();
                self.policy_authority = self.policy.clone();
                self.context_verified = true;
                self.stage = "refreshRequired".into();
                self.title("Asistan")?;
                self.message("Açık kariyer veya takım değişti ya da henüz yüklenmedi. Güncel kulübün için Load Game’e bas.")?;
            }
            ResumeDecision::Disconnected => {
                self.context_verified = false;
                self.stage = "resumeUnavailable".into();
                self.title("Asistan")?;
                self.message("Oyun bağlantısı hazır değil. Kaldığın yer korunuyor; bağlantı hazır olduğunda Asistan’ı yeniden aç.")?;
            }
            ResumeDecision::RefreshRequired => {
                self.discard_projection();
                self.refresh_projection = false;
                self.refresh_required = true;
                self.context_verified = true;
                self.stage = "refreshRequired".into();
                self.message("Aynı kariyer açık; Asistan verileri yenilenmeli. Önceki değerler gösterilmiyor.")?;
            }
        }
        self.render_screen()
    }
    fn update(&mut self, config: &Config) -> Result<()> {
        if CLOSE.swap(false, Ordering::AcqRel) || (self.page.is_some() && !self.current()?) {
            self.close()?;
        }
        if OPEN.swap(false, Ordering::AcqRel) {
            self.open()?;
        }
        if let Some(result) = take_result(&mut self.resume_receiver) {
            self.last_resume_millis = self
                .resume_started
                .take()
                .map(|start| start.elapsed().as_millis().min(u64::MAX as u128) as u64);
            let result = result.and_then(|(value, observed)| self.finish_resume(value, observed));
            if let Err(error) = result {
                self.context_verified = false;
                self.stage = "resumeFailed".into();
                self.error = Some(error.clone());
                self.message(&error)?;
                self.render_screen()?;
            }
            if let Some(button) = self.load_button {
                let button = self.runtime.object(button)?;
                self.ui.enabled(
                    &mut self.runtime,
                    button,
                    self.pending_tactic.is_none() && self.pending_staff.is_none(),
                )?;
            }
        }
        // Revocation is independent of an outstanding capture/write request.
        if let Some(result) = take_result(&mut self.policy_receiver) {
            match result {
                Ok((policy, readiness, observed)) => {
                    self.observe_policy(policy, observed)?;
                    if readiness["state"] != "ready" {
                        self.discard_projection();
                        self.refresh_required = true;
                        self.refresh_projection = false;
                        self.render_screen()?;
                    } else if self.staff.publication
                        && self.pending_staff.is_none()
                        && self.roster.is_none()
                    {
                        // A terminal Staff row may precede its host's capture
                        // publication. Only Ready schedules a Rust projection;
                        // never retry the original native mutation or capture.
                        self.refresh_required = false;
                        self.refresh_projection = true;
                    } else if self.roster.as_ref().is_some_and(|r| {
                        !observation_ready(&readiness, &r.summary["rosterRevision"])
                    }) {
                        self.discard_projection();
                        self.refresh_projection = true;
                        self.render_screen()?;
                    }
                }
                Err(error) => {
                    self.visibility_barrier = Some(Instant::now());
                    self.discard_projection();
                    self.policy = Value::Null;
                    self.refresh_projection = true;
                    if self.receiver_kind == PendingKind::Read {
                        self.receiver = None;
                    }
                    self.render_screen()?;
                    self.message(&error)?;
                }
            }
        }
        if EVENT.load(Ordering::Acquire) == 519
            && self
                .templates
                .staging
                .as_ref()
                .is_some_and(|stage| stage.active)
        {
            let _ = EVENT.compare_exchange(519, 0, Ordering::AcqRel, Ordering::Acquire);
            if let Some(stage) = self.templates.staging.as_mut() {
                stage.active = false;
                stage.message = Some("İnceleme durduruldu; sepete eklenenler korunuyor.".into());
            }
            self.render_screen()?;
        }
        if (self.pending_tactic.is_some() || self.pending_staff.is_some())
            && LOAD.swap(false, Ordering::AcqRel)
        {
            self.message(
                "Önce devam eden işlemin durumunu doğrula. Load Game isteği başlatılmadı.",
            )?;
        }
        self.update_ai(config)?;
        self.update_appearance(config)?;
        if let Some(result) = take_result(&mut self.receiver) {
            if let Some(button) = self.load_button {
                let button = self.runtime.object(button)?;
                self.ui.enabled(
                    &mut self.runtime,
                    button,
                    self.pending_tactic.is_none() && self.pending_staff.is_none(),
                )?;
            }
            let guarded = match &result {
                Ok(
                    Response::Ratings { data, .. }
                    | Response::Detail(data)
                    | Response::Inspection(data)
                    | Response::Journal(data)
                    | Response::Local { data, .. }
                    | Response::Template { data, .. }
                    | Response::TemplateStage { data, .. }
                    | Response::Tactics { data, .. }
                    | Response::TacticReview { data, .. }
                    | Response::NormalTacticPreview { data, .. }
                    | Response::NormalTacticJournal { data, .. }
                    | Response::StaffRead { data, .. }
                    | Response::AiEditReview { data, .. }
                    | Response::AiTacticReview { data, .. }
                    | Response::TacticFileSaved { data, .. },
                ) => Some(data),
                _ => None,
            };
            if let Some(data) = guarded.filter(|data| response_allowed(&data.policy, &self.policy))
            {
                if let Some(revision) = data.ratings_revision {
                    self.advance_ratings_revision(revision);
                }
            }
            match result {
                Ok(Response::Reports {
                    result,
                    revision,
                    call,
                    selection,
                }) => self.finish_report_call(result, revision, call, selection)?,
                Ok(Response::Ratings { data, action }) => {
                    if response_allowed(&data.policy, &self.policy)
                        && data
                            .ratings_revision
                            .is_some_and(|revision| revision >= self.minimum_ratings_revision)
                    {
                        self.save_drafts()?;
                        self.ratings.inputs.clear();
                        let written = !matches!(action, RatingAction::Read);
                        match action {
                            RatingAction::Role(id) => {
                                self.ratings.drafts.remove(&id);
                            }
                            RatingAction::Criteria => self.ratings.penalty = None,
                            RatingAction::Reset => {
                                self.ratings.drafts.clear();
                                self.ratings.penalty = None;
                            }
                            RatingAction::Read => {}
                        }
                        self.ratings.install(data.value)?;
                        if !self.ratings_projection_ready {
                            self.refresh_projection |= self.roster.is_some();
                        }
                        self.ratings.notice=Some(if written {"Yerel analiz ayarları kaydedildi. Güncel Asistan puanları hazırlanıyor; oyunda veri değiştirilmedi."} else {"Güncel analiz ayarları okundu. Korunan taslaklar daha eski sürüme aitse yeniden kurulmalı."}.into());
                        self.render_screen()?;
                    } else {
                        self.observe_policy(data.policy, data.observed)?;
                        self.ratings.reload = true;
                        self.ratings.notice=Some("Analiz ayarları farklı bir oturumda yanıtlandı. Güncel ayarları yeniden oku; kaydetme isteği tekrar gönderilmez.".into());
                    }
                }
                Ok(Response::StaffRead {
                    data,
                    kind,
                    revision,
                    person_uid,
                }) => self.staff_accept_read(data, kind, revision, person_uid)?,
                Ok(Response::StaffOutcome { id, result }) => self.staff_finish(id, result)?,
                Ok(Response::NormalTacticOutcome { id, result }) => {
                    self.finish_normal_tactic(id, result, config)?
                }
                Ok(Response::NormalTacticPreview { data, revision }) => {
                    if response_allowed(&data.policy, &self.policy)
                        && self.pending_tactic.is_none()
                        && self.pending_staff.is_none()
                        && self.context_verified
                        && !self.refresh_required
                        && self
                            .roster
                            .as_ref()
                            .is_some_and(|roster| roster.summary["rosterRevision"] == revision)
                        && validate_normal_tactic_preview(
                            &data.value,
                            &revision,
                            &self.normal_tactic_draft(),
                            &self.policy,
                        )
                        .is_ok()
                    {
                        self.tactics.normal_preview = data.value;
                        self.tactics.normal_policy = data.policy;
                        self.render_screen()?;
                    }
                }
                Ok(Response::NormalTacticJournal { data, revision }) => {
                    if response_allowed(&data.policy, &self.policy)
                        && self.pending_tactic.is_none()
                        && self.pending_staff.is_none()
                        && self.context_verified
                        && !self.refresh_required
                        && self
                            .roster
                            .as_ref()
                            .is_some_and(|roster| roster.summary["rosterRevision"] == revision)
                    {
                        self.tactics.journal = data.value;
                        self.tactics.journal_offset = self.tactics.journal_offset.min(
                            self.tactics
                                .journal
                                .as_array()
                                .map_or(0, Vec::len)
                                .saturating_sub(1)
                                / 10
                                * 10,
                        );
                        self.render_screen()?;
                    }
                }
                Ok(Response::Workspace(reply)) => self.finish_workspace(*reply)?,
                Ok(Response::Template {
                    data,
                    revision,
                    kind,
                }) => {
                    if response_allowed(&data.policy, &self.policy)
                        && self.ratings_reply_allowed(&data)
                        && self.context_verified
                        && !self.refresh_required
                        && self.policy["editorEnabled"] == true
                        && self
                            .roster
                            .as_ref()
                            .is_some_and(|r| r.summary["rosterRevision"] == revision)
                    {
                        match kind {
                            TemplateReply::List | TemplateReply::Saved | TemplateReply::Deleted => {
                                self.templates.list = data.value;
                                if self.selected_template().is_none() {
                                    self.templates.selected = None;
                                }
                                let count = self.templates.list.as_array().map_or(0, Vec::len);
                                self.templates.list_offset = self
                                    .templates
                                    .list_offset
                                    .min(count.saturating_sub(1) / 8 * 8);
                            }
                            TemplateReply::Preview => {
                                if data.value["rosterRevision"] != revision
                                    || data.value["policyRevision"] != self.policy["revision"]
                                    || data.value["requiresInspection"] != true
                                    || data.value["items"]
                                        .as_array()
                                        .is_none_or(|items| items.is_empty() || items.len() > 16)
                                {
                                    return Err(
                                        "Önizleme güncel çalışma alanıyla eşleşmiyor.".into()
                                    );
                                }
                                self.templates.preview = data.value;
                                self.templates.staging = None;
                                self.templates.tab = 4;
                                self.templates.target_picker = false;
                            }
                        }
                        self.render_screen()?;
                    } else {
                        self.observe_policy(data.policy, data.observed)?;
                    }
                }
                Ok(Response::TemplateStage {
                    data,
                    revision,
                    index,
                }) => {
                    if let Err(error) = self.finish_template_stage(data, revision, index) {
                        if let Some(stage) = self.templates.staging.as_mut() {
                            stage.active = false;
                            stage.message = Some(error.clone());
                        }
                        self.message(&error)?;
                    }
                    if let Some(stage) = self.templates.staging.as_mut() {
                        if stage.index >= stage.items.len() && !stage.items.is_empty() {
                            stage.active = false;
                            stage.message=Some("İnceleme tamamlandı. Taslaklar sepette; oyun henüz değiştirilmedi.".into());
                        }
                    }
                    self.render_screen()?;
                }
                Ok(Response::AiEditReview {
                    data,
                    revision,
                    turn,
                    scope,
                    host,
                }) => {
                    let same_turn = self.ai.last_edit_turn.as_ref().is_some_and(|current| {
                        current.id == turn && current.scope == scope && current.host == host
                    });
                    if response_allowed(&data.policy, &self.policy)
                        && self.context_verified
                        && !self.refresh_required
                        && self.policy["editorEnabled"] == true
                        && same_turn
                        && self.ai_edit_review_ready()
                        && self
                            .roster
                            .as_ref()
                            .is_some_and(|roster| roster.summary["rosterRevision"] == revision)
                    {
                        validate_ai_edit_review(&data.value, &revision, &self.policy)?;
                        let roster = self.roster.as_ref().ok_or("Güncel kadro bulunamadı.")?;
                        if data.value["plan"]["items"]
                            .as_array()
                            .into_iter()
                            .flatten()
                            .any(|item| {
                                !roster.players.iter().any(|player| {
                                    player["id"] == item["playerId"]
                                        && player["name"] == item["playerName"]
                                })
                            })
                        {
                            return Err(
                                "AI planındaki bir oyuncu güncel kadroyla eşleşmiyor.".into()
                            );
                        }
                        self.ai.edit_review = data.value;
                        self.ai.edit_policy = self.policy.clone();
                        self.ai.reviewed_edit_turn = Some(AiDraftTurn {
                            id: turn,
                            scope,
                            host,
                        });
                        self.templates.tab = 5;
                        self.navigation_state.go(Screen::Templates);
                        self.render_screen()?;
                    } else {
                        self.observe_policy(data.policy, data.observed)?;
                    }
                }
                Ok(Response::AiTacticReview {
                    data,
                    revision,
                    turn,
                    scope,
                    host,
                }) => {
                    let same_turn = self.ai.last_tactic_turn.as_ref().is_some_and(|current| {
                        current.id == turn && current.scope == scope && current.host == host
                    });
                    if response_allowed(&data.policy, &self.policy)
                        && self.ratings_reply_allowed(&data)
                        && self.context_verified
                        && !self.refresh_required
                        && same_turn
                        && self.ai_tactic_review_ready()
                        && self
                            .roster
                            .as_ref()
                            .is_some_and(|r| r.summary["rosterRevision"] == revision)
                    {
                        self.accept_tactic_file_review(data, &revision, turn, scope, host)?;
                    } else {
                        self.observe_policy(data.policy, data.observed)?;
                    }
                }
                Ok(Response::TacticFileSaved { data, revision }) => {
                    if response_allowed(&data.policy, &self.policy)
                        && self.context_verified
                        && !self.refresh_required
                        && self
                            .local_revision()
                            .is_ok_and(|current| current == revision)
                        && self.tactics.file_review["payloadSha256"] == data.value["payloadSha256"]
                    {
                        self.tactics.file_saved = data.value;
                        self.render_screen()?;
                    } else {
                        self.observe_policy(data.policy, data.observed)?;
                    }
                }
                Ok(Response::Tactics { data, revision }) => {
                    if response_allowed(&data.policy, &self.policy)
                        && self.ratings_reply_allowed(&data)
                        && self.context_verified
                        && !self.refresh_required
                        && self
                            .roster
                            .as_ref()
                            .is_some_and(|r| r.summary["rosterRevision"] == revision)
                    {
                        self.tactics.file_index = 0;
                        self.tactics.files = data.value.clone();
                        self.tactics.catalog = data.value["catalog"].clone();
                        self.tactics.snapshot = data.value["snapshot"].clone();
                        self.tactics.readiness = data.value["readiness"].clone();
                        let count = self.tactic_associations().len();
                        self.tactics.association =
                            self.tactics.association.min(count.saturating_sub(1));
                        self.tactics.association_page = self
                            .tactics
                            .association_page
                            .min(count.saturating_sub(1) / 16 * 16);
                        self.tactics.option_page = 0;
                        self.render_screen()?;
                    } else {
                        self.observe_policy(data.policy, data.observed)?;
                    }
                }
                Ok(Response::TacticReview { data, revision }) => {
                    if response_allowed(&data.policy, &self.policy)
                        && self.ratings_reply_allowed(&data)
                        && self.context_verified
                        && !self.refresh_required
                        && self
                            .roster
                            .as_ref()
                            .is_some_and(|r| r.summary["rosterRevision"] == revision)
                    {
                        self.tactics.review = data.value;
                        self.render_screen()?;
                    } else {
                        self.observe_policy(data.policy, data.observed)?;
                    }
                }
                Ok(Response::Detail(data)) => {
                    if response_allowed(&data.policy, &self.policy)
                        && self.ratings_reply_allowed(&data)
                        && self.selected == data.value["detail"]["player"]["id"].as_u64()
                        && self.roster.as_ref().is_some_and(|r| {
                            r.summary["rosterRevision"] == data.value["rosterRevision"]
                        })
                    {
                        self.detail = data.value;
                        self.render_screen()?;
                    } else {
                        self.observe_policy(data.policy, data.observed)?;
                    }
                }
                Ok(Response::Inspection(data)) => {
                    if response_allowed(&data.policy, &self.policy)
                        && self.ratings_reply_allowed(&data)
                        && self.selected == data.value["playerId"].as_u64()
                        && self.roster.as_ref().is_some_and(|r| {
                            r.summary["rosterRevision"] == data.value["context"]["captureRevision"]
                        })
                    {
                        self.inspection = data.value;
                        self.render_screen()?;
                    } else {
                        self.observe_policy(data.policy, data.observed)?;
                    }
                }
                Ok(Response::Edit { value, host }) => self.finish_edit(value, host, config)?,
                Ok(Response::Batch { value, host }) => {
                    if let Err(error) = self.finish_batch(value, host, config) {
                        self.batch_failures = self.batch_failures.saturating_add(1);
                        self.batch_polled = Instant::now();
                        self.error = Some(error.clone());
                        self.message(&error)?;
                        self.render_screen()?;
                    }
                }
                Ok(Response::Local {
                    view,
                    data,
                    revision,
                    player,
                }) => {
                    if matches!(view, LocalView::ListChange)
                        && response_allowed(&data.policy, &self.policy)
                    {
                        // A known local write may finish after page detach.
                        // Keep only its selection hint until a verified read;
                        // never replay the rename/import/duplicate request.
                        self.local.reload = true;
                        self.local.preferred_list =
                            data.value["selectedListId"].as_i64().filter(|id| *id > 0);
                    }
                    if response_allowed(&data.policy, &self.policy)
                        && self.ratings_reply_allowed(&data)
                        && self.context_verified
                        && !self.refresh_required
                        && self
                            .roster
                            .as_ref()
                            .is_some_and(|r| r.summary["rosterRevision"] == revision)
                        && (!matches!(view, LocalView::Development) || player == self.selected)
                    {
                        match view {
                            LocalView::Finance {
                                kind,
                                offset,
                                sequence,
                            } => {
                                self.accept_finance(data, &revision, kind, offset, sequence)?;
                            }
                            LocalView::Staff => self.local.staff = data.value,
                            LocalView::ListChange => {
                                let selected =
                                    data.value["selectedListId"].as_i64().filter(|id| *id > 0);
                                if selected != self.local.list {
                                    self.local.list_offset = 0;
                                }
                                self.local.list = selected;
                                self.local.preferred_list = selected;
                                self.local.lists = Value::Null;
                                self.local.list_page = Value::Null;
                                self.local.list_membership = Value::Null;
                                self.local.list_tab = 0;
                                self.local.list_preview = Value::Null;
                                self.local.list_preview_input.clear();
                                self.local.list_matched_confirm = false;
                                self.local.reload = true;
                                self.message(
                                    "Asistan listesi kaydedildi; güncel liste sayfası okunuyor.",
                                )?;
                            }
                            LocalView::ListFiles => {
                                if self.local.list_preview_is_file {
                                    self.local.list_preview = Value::Null;
                                    self.local.list_matched_confirm = false;
                                }
                                self.local.list_files = data.value;
                                let files = self.local.list_files["files"]
                                    .as_array()
                                    .ok_or("Dosya listesi doğrulanamadı.")?;
                                if !files.iter().any(|file| {
                                    file["fileName"].as_str()
                                        == self.local.list_file_selected.as_deref()
                                }) {
                                    self.local.list_file_selected = files
                                        .first()
                                        .and_then(|file| file["fileName"].as_str())
                                        .map(str::to_owned);
                                    self.local.list_preview = Value::Null;
                                    self.local.list_matched_confirm = false;
                                }
                                self.local.list_file_offset = self
                                    .local
                                    .list_file_offset
                                    .min(files.len().saturating_sub(1) / 8 * 8);
                            }
                            LocalView::ListFilePreview => {
                                if data.value["fileName"].as_str()
                                    == self.local.list_file_selected.as_deref()
                                {
                                    self.save_drafts()?;
                                    self.local.inputs.clear();
                                    self.local.list_preview = data.value;
                                    self.local.list_preview_is_file = true;
                                    self.local.list_preview_input.clear();
                                    self.local.list_matched_confirm = false;
                                    self.local.list_import_offset =
                                        self.local.list_preview["offset"].as_u64().unwrap_or(0)
                                            as usize;
                                    if self
                                        .local
                                        .fields
                                        .get("listImportName")
                                        .is_none_or(|name| name.trim().is_empty())
                                    {
                                        if let Some(name) = self.local.list_preview["name"].as_str()
                                        {
                                            self.local
                                                .fields
                                                .insert("listImportName".into(), name.into());
                                        }
                                    }
                                }
                            }
                            LocalView::ListImportPreview => {
                                self.save_drafts()?;
                                self.local.inputs.clear();
                                let input = data.value["inputJson"]
                                    .as_str()
                                    .ok_or("Liste JSON önizlemesi doğrulanamadı.")?;
                                if self.local.fields.get("listJson").map(String::as_str)
                                    == Some(input)
                                {
                                    self.local.list_preview = data.value["preview"].clone();
                                    self.local.list_preview_is_file = false;
                                    self.local.list_preview_input = input.into();
                                    self.local.list_matched_confirm = false;
                                    self.local.list_import_offset = 0;
                                    if self
                                        .local
                                        .fields
                                        .get("listImportName")
                                        .is_none_or(|name| name.trim().is_empty())
                                    {
                                        if let Some(name) = self.local.list_preview["name"].as_str()
                                        {
                                            self.local
                                                .fields
                                                .insert("listImportName".into(), name.into());
                                        }
                                    }
                                } else {
                                    self.local.list_preview = Value::Null;
                                    self.local.list_matched_confirm = false;
                                    self.message("JSON metni önizleme sırasında değişti. Güncel metni yeniden önizle.")?;
                                }
                            }
                            LocalView::ExportOptions => {
                                self.local.export_options = data.value;
                                let columns = self.local.export_options["columns"]
                                    .as_array()
                                    .ok_or("CSV alan listesi doğrulanamadı.")?;
                                self.local.export_columns.retain(|key| {
                                    columns.iter().any(|column| {
                                        column["key"] == *key
                                            && (column["private"] != true
                                                || self.policy["hiddenInformation"] == true)
                                    })
                                });
                                if !self.local.export_initialized {
                                    self.local.export_columns = columns
                                        .iter()
                                        .filter(|column| column["private"] == false)
                                        .filter_map(|column| {
                                            column["key"].as_str().map(str::to_owned)
                                        })
                                        .collect();
                                    self.local.export_initialized = true;
                                }
                                let count = columns
                                    .iter()
                                    .filter(|column| {
                                        column["private"] != true
                                            || self.policy["hiddenInformation"] == true
                                    })
                                    .count();
                                self.local.export_column_offset = self
                                    .local
                                    .export_column_offset
                                    .min(count.saturating_sub(1) / 8 * 8);
                                self.local.export_options_reload = false;
                            }
                            LocalView::QuickTools => {
                                self.local.quick_history = data.value["history"].clone();
                                self.local.quick_help = data.value["help"].clone();
                                let count = self.local.quick_history["entries"]
                                    .as_array()
                                    .map_or(0, Vec::len);
                                self.local.quick_history_offset = self
                                    .local
                                    .quick_history_offset
                                    .min(count.saturating_sub(1) / 8 * 8);
                                self.local.quick_tools_reload = false;
                            }
                            LocalView::Favourites => {
                                self.local.favourites = data.value;
                                let count = self.local.favourites.as_array().map_or(0, Vec::len);
                                self.local.favourite_offset = self
                                    .local
                                    .favourite_offset
                                    .min(count.saturating_sub(1) / 25 * 25);
                            }
                            LocalView::Filters => {
                                self.local.filters = data.value["items"].clone();
                                if let Some(id) = data.value["selectedId"].as_str() {
                                    if self
                                        .local
                                        .filters
                                        .as_array()
                                        .into_iter()
                                        .flatten()
                                        .any(|row| row["id"] == id)
                                    {
                                        self.local.filter_selected = Some(id.into());
                                    }
                                }
                                if !self
                                    .local
                                    .filters
                                    .as_array()
                                    .into_iter()
                                    .flatten()
                                    .any(|row| {
                                        row["id"].as_str() == self.local.filter_selected.as_deref()
                                    })
                                {
                                    self.local.filter_selected = None;
                                }
                                let count = self.local.filters.as_array().map_or(0, Vec::len);
                                self.local.filter_offset = self
                                    .local
                                    .filter_offset
                                    .min(count.saturating_sub(1) / 8 * 8);
                            }
                            LocalView::Search => {
                                if data.value["scope"] == "currentRoster" {
                                    self.local.quick_running =
                                        data.value["query"].as_str().map(str::to_owned);
                                    self.local.quick_tools_reload = true;
                                }
                                self.local.search = data.value;
                            }
                            LocalView::Lists => {
                                self.local.lists = data.value["lists"].clone();
                                self.local.list_page = data.value["page"].clone();
                                self.local.list_membership =
                                    data.value["selectedPlayerMembership"].clone();
                                self.local.list = data.value["selectedListId"].as_i64();
                                self.local.preferred_list = None;
                                self.local.list_offset =
                                    self.local.list_page["offset"].as_u64().unwrap_or(0) as usize;
                                if let Some(filter_id) = self.local.query["listId"].as_i64() {
                                    if !self
                                        .local
                                        .lists
                                        .as_array()
                                        .into_iter()
                                        .flatten()
                                        .any(|list| list["id"] == filter_id)
                                    {
                                        if let Some(query) = self.local.query.as_object_mut() {
                                            query.remove("listId");
                                        }
                                        self.local.search = Value::Null;
                                    }
                                }
                            }
                            LocalView::Comparison => self.local.comparison = data.value,
                            LocalView::Development => {
                                self.local.development = data.value;
                                self.local.development_player = player;
                            }
                        }
                        self.render_screen()?;
                    } else {
                        self.observe_policy(data.policy, data.observed)?;
                    }
                }
                Ok(Response::ListExport { value, host }) => {
                    if self.policy_authority["hostInstance"].as_str() == Some(&host)
                        && value["location"] == "İndirilenler"
                        && value["entryCount"]
                            .as_u64()
                            .is_some_and(|count| count <= 5000)
                    {
                        if let Some(name) = value["fileName"].as_str().filter(|name| {
                            !name.is_empty()
                                && name.len() <= 200
                                && name.ends_with(".json")
                                && !name.contains(['/', '\\'])
                                && !name.chars().any(char::is_control)
                        }) {
                            let notice = format!(
                                "Asistan liste JSON’u kaydedildi: {name} · İndirilenler · {} referans",
                                value["entryCount"]
                            );
                            self.local.export_notice = Some(notice.clone());
                            self.message(&notice)?;
                            self.render_screen()?;
                        } else {
                            self.message("Liste dışa aktarma yanıtı doğrulanamadı; İndirilenler’i kontrol et.")?;
                        }
                    } else {
                        self.message("Liste dışa aktarmanın güncel yanıtı alınamadı; İndirilenler’i kontrol et.")?;
                    }
                }
                Ok(Response::ConversationExport { value, host }) => {
                    if self.policy_authority["hostInstance"].as_str() == Some(&host)
                        && value["location"] == "İndirilenler"
                        && value["messageCount"]
                            .as_u64()
                            .is_some_and(|count| count <= 40)
                    {
                        if let Some(name) = value["fileName"].as_str().filter(|name| {
                            !name.is_empty()
                                && name.len() <= 200
                                && name.ends_with(".json")
                                && !name.contains(['/', '\\'])
                                && !name.chars().any(char::is_control)
                        }) {
                            let notice = format!(
                                "Kayıtlı sohbet JSON olarak kaydedildi: {name} · İndirilenler · {} mesaj",
                                value["messageCount"]
                            );
                            self.local.export_notice = Some(notice.clone());
                            self.message(&notice)?;
                            self.render_screen()?;
                        } else {
                            self.message("JSON dışa aktarma yanıtı doğrulanamadı; İndirilenler’i kontrol et.")?;
                        }
                    } else {
                        self.message("JSON dışa aktarmanın güncel yanıtı alınamadı; İndirilenler’i kontrol et.")?;
                    }
                }
                Ok(Response::Export { value, host }) => {
                    if self.policy_authority["hostInstance"].as_str() == Some(&host)
                        && value["location"] == "İndirilenler"
                    {
                        if let Some(name) = value["fileName"].as_str().filter(|name| {
                            !name.is_empty()
                                && name.len() <= 200
                                && !name.contains(['/', '\\'])
                                && !name.chars().any(char::is_control)
                        }) {
                            let notice = format!("CSV kaydedildi: {name} · İndirilenler");
                            self.local.export_notice = Some(notice.clone());
                            self.message(&notice)?;
                            self.render_screen()?;
                        } else {
                            self.message(
                                "Dışa aktarma yanıtı doğrulanamadı; İndirilenler’i kontrol et.",
                            )?;
                        }
                    }
                }
                Ok(Response::Journal(data)) => {
                    if response_allowed(&data.policy, &self.policy) {
                        self.journal = data.value;
                        if self.last_operation.is_none() {
                            self.last_operation = self
                                .journal
                                .as_array()
                                .into_iter()
                                .flatten()
                                .filter_map(UndoToken::from_receipt)
                                .find(|token| {
                                    token.matches(
                                        self.selected,
                                        self.roster
                                            .as_ref()
                                            .and_then(|r| r.summary["rosterRevision"].as_str()),
                                    )
                                });
                        }
                        self.render_screen()?;
                    } else {
                        self.observe_policy(data.policy, data.observed)?;
                    }
                }
                Err(error) => {
                    let finance_failed = self.finance.failed_read();
                    if let Some(stage) =
                        self.templates.staging.as_mut().filter(|stage| stage.active)
                    {
                        stage.active = false;
                        stage.message = Some(error.clone());
                    }
                    if self.batch_id.is_some() && self.batch_active {
                        self.batch_failures = self.batch_failures.saturating_add(1);
                        self.batch_polled = Instant::now();
                    }
                    if self.receiver_kind == PendingKind::Mutation {
                        self.refresh_required = true;
                    }
                    self.message(&error)?;
                    self.stage = "requestFailed".into();
                    self.error = Some(error);
                    if finance_failed && self.page.is_some() {
                        self.render_screen()?;
                    }
                }
            }
        }
        if self.page.is_some()
            && self.resume_needed
            && self.receiver.is_none()
            && self.resume_receiver.is_none()
        {
            self.begin_resume(config)?;
        }
        if self.page.is_some()
            && self.receiver.is_none()
            && !self.resume_needed
            && self.resume_receiver.is_none()
            && !self.batch_active
            && self.pending_tactic.is_none()
            && self.pending_staff.is_none()
            && LOAD.swap(false, Ordering::AcqRel)
        {
            self.load_clicks += 1;
            self.tactic_notice = None;
            self.tactic_publication = false;
            self.completion_notice = None;
            self.completion_batch_counts = None;
            self.confirmed_capture = None;
            self.refresh_required = false;
            self.stage = "loading".into();
            self.error = None;
            self.context_verified = false;
            self.discard_projection();
            self.last_operation = None;
            self.policy = Value::Null;
            self.refresh_projection = false;
            self.title("Takım algılanıyor…")?;
            self.message("Aktif menajer, kulüp ve kadro okunuyor…")?;
            self.render_screen()?;
            let button = self
                .runtime
                .object(self.load_button.ok_or("Load Game hazır değil")?)?;
            self.ui.enabled(&mut self.runtime, button, false)?;
            self.ui.text(&mut self.runtime, button, "Kadro okunuyor…")?;
            let path = config.bridge.clone();
            self.begin(move || {
                Ok(workspace_response(
                    &path,
                    WorkspacePurpose::Load,
                    WorkspaceSelection::default(),
                ))
            })?;
            self.receiver_kind = PendingKind::Capture;
        }
        if self.page.is_some()
            && self.receiver.is_none()
            && self.context_verified
            && self.refresh_projection
            && self.pending_tactic.is_none()
            && self.pending_staff.is_none()
            && !self.ratings.uncertain
            && !self.policy.is_null()
        {
            self.refresh_projection = false;
            let path = config.bridge.clone();
            // Weight changes invalidate Rust scores only. Reprojection must
            // never trigger the optional native scalar inspection.
            let selection = if self.ratings_projection_ready {
                self.workspace_selection()
            } else {
                WorkspaceSelection {
                    player: self.selected,
                    field: None,
                }
            };
            self.begin(move || {
                Ok(workspace_response(
                    &path,
                    WorkspacePurpose::Projection,
                    selection,
                ))
            })?;
        }
        if self.page.is_some() && self.receiver.is_none() {
            let event = EVENT.swap(0, Ordering::AcqRel);
            if event != 0
                && workspace_event_allowed(
                    self.context_verified,
                    self.navigation_state.current,
                    event,
                )
            {
                self.handle_event(event, config)?;
            }
        }
        if self.page.is_some()
            && self.context_verified
            && !self.refresh_required
            && self.roster.is_some()
            && self.receiver.is_none()
            && self.resume_receiver.is_none()
            && !self.resume_needed
            && !self.refresh_projection
            && self.navigation_state.current == Screen::Analysis
            && self.reports.active
            && self.reports.reload
        {
            self.reports.reload = false;
            if let Err(error) = self.report_read(config) {
                self.reports.notice = Some(error);
                self.render_screen()?;
            }
        }
        if self.page.is_some()
            && self.context_verified
            && !self.refresh_required
            && self.roster.is_some()
            && self.receiver.is_none()
            && self.resume_receiver.is_none()
            && !self.resume_needed
            && !self.refresh_projection
            && self.local.reload
            && matches!(
                self.navigation_state.current,
                Screen::Scouting
                    | Screen::Staff
                    | Screen::Shortlists
                    | Screen::Comparison
                    | Screen::Development
                    | Screen::Favourites
                    | Screen::Filters
            )
        {
            self.local.reload = false;
            match self.navigation_state.current {
                Screen::Staff => self.read_staff(config, false)?,
                Screen::Favourites => self.local_read(
                    config,
                    LocalView::Favourites,
                    "favouritePlayers",
                    json!({}),
                    false,
                )?,
                Screen::Filters => self.local_read(
                    config,
                    LocalView::Filters,
                    "savedPlayerFilters",
                    json!({}),
                    false,
                )?,
                Screen::Scouting => {
                    if self.local.quick_mode {
                        if let Some(query) = self.local.quick_running.clone() {
                            self.quick_search(config, query)?;
                        } else {
                            self.quick_tools(config, false)?;
                        }
                    } else {
                        self.search_local(config)?;
                    }
                }
                Screen::Shortlists => self.local_read(
                    config,
                    LocalView::Lists,
                    "shortlistWorkspace",
                    json!({}),
                    false,
                )?,
                Screen::Comparison if self.local.compare_ids.len() >= 2 => self.local_read(
                    config,
                    LocalView::Comparison,
                    "comparePlayers",
                    json!({"ids":self.local.compare_ids}),
                    false,
                )?,
                Screen::Development if self.selected.is_some() => self.local_read(
                    config,
                    LocalView::Development,
                    "playerHistory",
                    json!({"playerId":self.selected}),
                    false,
                )?,
                _ => {}
            }
        }
        if self.page.is_some()
            && self.context_verified
            && !self.refresh_required
            && self.roster.is_some()
            && self.receiver.is_none()
            && self.resume_receiver.is_none()
            && !self.resume_needed
            && !self.refresh_projection
            && self.local.quick_tools_reload
            && self.local.quick_mode
            && self.navigation_state.current == Screen::Scouting
        {
            self.quick_tools(config, false)?;
        }
        if self.page.is_some()
            && self.context_verified
            && !self.refresh_required
            && self.roster.is_some()
            && self.receiver.is_none()
            && self.resume_receiver.is_none()
            && !self.resume_needed
            && !self.refresh_projection
            && self.navigation_state.current == Screen::Analysis
            && self.local.export_open
            && self.local.export_options_reload
        {
            self.local.export_options_reload = false;
            self.local_read(
                config,
                LocalView::ExportOptions,
                "rosterExportOptions",
                json!({}),
                false,
            )?;
        }
        if self.page.is_some()
            && self.context_verified
            && !self.refresh_required
            && self.roster.is_some()
            && self.receiver.is_none()
            && self.resume_receiver.is_none()
            && !self.resume_needed
            && !self.refresh_projection
            && self.tactics.reload
            && self.navigation_state.current == Screen::Tactics
        {
            self.begin_tactics_read(config)?;
        }
        if self.page.is_some()
            && self.context_verified
            && !self.refresh_required
            && self.receiver.is_none()
            && self.resume_receiver.is_none()
            && !self.resume_needed
            && !self.refresh_projection
        {
            if self
                .templates
                .staging
                .as_ref()
                .is_some_and(|stage| stage.active && stage.index < stage.items.len())
            {
                if let Err(error) = self.begin_template_stage(config) {
                    if let Some(stage) = self.templates.staging.as_mut() {
                        stage.active = false;
                        stage.message = Some(error.clone());
                    }
                    self.message(&error)?;
                    self.render_screen()?;
                }
            } else if self.navigation_state.current == Screen::Templates
                && self.templates.tab != 5
                && self.templates.reload
                && self.policy["editorEnabled"] == true
            {
                self.template_call(
                    config,
                    TemplateReply::List,
                    "editTemplates",
                    json!({}),
                    false,
                )?;
            }
        }
        if self.page.is_some()
            && self.batch_active
            && self.batch_failures < 5
            && self.receiver.is_none()
            && self.resume_receiver.is_none()
            && !self.resume_needed
            && self.batch_polled.elapsed() >= Duration::from_millis(800)
        {
            if let Some(id) = self.batch_id.clone() {
                self.begin_batch_call(config, "editBatchStatus", json!({"batchId":id}), false)?;
            }
        }
        if self.page.is_some()
            && self.context_verified
            && self.policy_receiver.is_none()
            && self.policy_checked.elapsed() >= Duration::from_secs(2)
        {
            self.policy_checked = Instant::now();
            let path = config.bridge.clone();
            let (sender, receiver) = mpsc::sync_channel(1);
            std::thread::Builder::new()
                .name("fm27-workspace-policy".into())
                .spawn(move || {
                    let observed = Instant::now();
                    let result = workspace_policy(&path).and_then(|policy| {
                        let readiness =
                            crate::overlay::bridge(&path, "observationStatus", json!({}))?;
                        if workspace_policy(&path)? != policy {
                            return Err("Bilgi tercihleri izlenirken değişti.".into());
                        }
                        Ok((policy, readiness, observed))
                    });
                    let _ = sender.send(result);
                })
                .map_err(|_| "Mod durumu izlenemedi.")?;
            self.policy_receiver = Some(receiver);
        }
        self.restore_scroll()?;
        self.restore_ai_scroll()?;
        if let Some(handle) = self.load_button {
            let button = self.runtime.object(handle)?;
            self.ui.enabled(
                &mut self.runtime,
                button,
                !self.batch_active
                    && self.receiver.is_none()
                    && self.resume_receiver.is_none()
                    && !self.resume_needed,
            )?;
        }
        Ok(())
    }
    fn publish(&mut self) {
        let geometry = self
            .page
            .and_then(|h| self.runtime.object(h).ok())
            .and_then(|object| self.ui.geometry(&mut self.runtime, object).ok());
        let row_count = self
            .rows
            .and_then(|h| self.runtime.object(h).ok())
            .and_then(|object| self.ui.children(&mut self.runtime, object).ok())
            .map(|children| {
                children
                    .into_iter()
                    .filter(|object| {
                        self.ui
                            .name(&mut self.runtime, *object)
                            .is_ok_and(|name| name.starts_with("FM27AssistantPlayer"))
                    })
                    .count()
            })
            .unwrap_or(0);
        let title = self
            .title
            .and_then(|h| self.runtime.object(h).ok())
            .and_then(|object| {
                let class = self
                    .ui
                    .class(
                        &self.runtime,
                        UI_IMAGE,
                        "UnityEngine.UIElements.TextElement",
                    )
                    .ok()?;
                let get = self
                    .ui
                    .method(
                        &mut self.runtime,
                        class,
                        "get_text",
                        &[],
                        "System.String",
                        false,
                    )
                    .ok()?;
                let text = self.runtime.invoke(get, object, &mut []).ok()?;
                self.runtime.value(text).as_str().map(str::to_owned)
            });
        let value = json!({"stage":self.stage,"error":self.error,"visible":self.page.is_some(),"exclusiveInputOwned":self.exclusive_input_owned,"contextVerified":self.context_verified,"resumePending":self.resume_needed || self.resume_receiver.is_some(),"resumes":self.resumes,"resumeMillis":self.last_resume_millis,"rosterPageOffset":self.offset,"selectedPlayer":self.selected,"savedScroll":self.saved_scroll,"scrollRestorePending":self.restore_scroll_frames>0,"rootName":PAGE_NAME,"parentName":"MenuBody","renderer":"Unity UI Toolkit","separateWindow":false,"title":title,"clubSelection":"currentManagerClubTeam","screen":self.navigation_state.current.label(),"policy":self.policy,"opens":self.opens,"loadClicks":self.load_clicks,"loads":self.loads,"confirmedNativeCapture":self.confirmed_capture.as_ref().map(|capture| &capture.summary),"refreshRequired":self.refresh_required,"navigationHandlers":self.navigation.len(),"paintedRows":row_count,"geometry":geometry,"roster":self.roster.as_ref().map(|r| &r.summary),"playerIds":self.roster.as_ref().map(|r|r.players.iter().map(|p|p["id"].clone()).collect::<Vec<_>>())});
        if let Ok(mut status) = STATUS.lock() {
            *status = Some(value);
        }
    }
}

fn prepared_template_request(
    item: &Value,
    inspection: &Value,
    drafts: &[CartDraft],
) -> Result<Option<Value>> {
    if inspection["playerId"] != item["playerId"]
        || inspection["context"]["playerUid"] != item["playerId"]
        || inspection["field"] != item["field"]
    {
        return Err("İnceleme bu hedef ve alanla eşleşmiyor.".into());
    }
    crate::panel_edits::project(
        &json!({"action":"inspect","playerId":item["playerId"],"field":item["field"]}),
        inspection.clone(),
    )?;
    let current = json!({"unit":inspection["unit"],"value":inspection["value"]});
    if !item["before"].is_null() && item["before"] != current {
        return Err(format!(
            "{} · {} değişmiş. İnceleme durdu; planı yeniden önizle. Sepete eklenenler korunuyor.",
            item["playerName"].as_str().unwrap_or("Oyuncu"),
            ui_field_label(item["field"].as_str().unwrap_or(""))
        ));
    }
    let context = &inspection["context"];
    let target = if context["clubId"].is_null() {
        context["playerUid"].clone()
    } else {
        context["clubId"].clone()
    };
    if drafts.iter().any(|draft| {
        draft.request["field"] == item["field"]
            && if draft.request["context"]["clubId"].is_null() {
                draft.request["context"]["playerUid"] == target
            } else {
                draft.request["context"]["clubId"] == target
            }
    }) {
        return Err(
            "Bu hedef ve alan sepette zaten var. İnceleme durdu; mevcut taslak değiştirilmedi."
                .into(),
        );
    }
    if current == item["after"] {
        return Ok(None);
    }
    if inspection["canEdit"] != true {
        return Err("Bu alan oyunda düzenlenebilir olarak doğrulanmadı.".into());
    }
    validate_contract_target(
        item["field"].as_str().unwrap_or(""),
        &item["after"]["value"],
        Some(inspection),
    )?;
    if matches!(
        current["unit"].as_str(),
        Some("positionProficiency" | "reputation")
    ) && item["after"]["value"].as_u64() == Some(0)
    {
        return Err("Bu alan için 0 yazılamaz; mevcut gözlem korunur.".into());
    }

    let params = crate::panel_edits::request(
        json!({"action":"apply","request":{"context":inspection["context"],"field":item["field"],"expectedBefore":current,"requestedAfter":item["after"]}}),
    )?;
    Ok(Some(params["request"].clone()))
}
// Public option identities only; actual target/property/event authority stays
// in the host/native adapter. Never infer a group from position or truncate.
// Presentation-only availability. Native owned_frame independently rejects
// before channel ownership while the shared contextual read path is unclosed.
fn normal_tactic_application_available() -> bool {
    false
}

const NORMAL_TACTIC_CHOICES: &[(i64, u64, &str)] = &[
    (21, 1_498_756_423, "MuchLowerTempo"),
    (21, 1_311_996_258, "LowerTempo"),
    (21, 1_496_610_426, "TempoNone"),
    (21, 1_345_339_954, "HigherTempo"),
    (21, 543_778_113, "MuchHigherTempo"),
    (1, 1_985_571_685, "PassingStyleMuchShorter"),
    (1, 1_146_434_657, "PassingStyleShorter"),
    (1, 1_483_944_022, "PassingDirectnessNone"),
    (1, 2_019_653_698, "PassingStyleMoreDirect"),
    (1, 1_867_543_624, "PassingStyleMuchMoreDirect"),
    (4, 1_716_541_542, "SetupMuchNarrowerInPossession"),
    (4, 1_111_652_208, "SetupNarrowerInPossession"),
    (4, 1_951_095_402, "TeamWidthNone"),
    (4, 1_244_744_824, "SetupWiderInPossession"),
    (4, 1_347_573_861, "SetupMuchWiderInPossession"),
    (5, 1_752_052_821, "BeMoreDisciplined"),
    (5, 1_934_574_368, "CreativeFreedomNone"),
    (5, 1_297_429_358, "BeMoreExpressive"),
    (7, 1_315_850_041, "WasteTimeLessOften"),
    (7, 1_329_030_726, "WasteTimeStandard"),
    (7, 1_733_973_351, "WasteTimeMoreOften"),
    (20, 1_817_268_034, "PassingReceptionIntoFeet"),
    (20, 1_196_126_273, "PassReceptionNone"),
    (20, 1_987_666_283, "PassingReceptionIntoSpace"),
    (24, 1_365_857_100, "PlayThroughPress"),
    (24, 1_732_331_848, "BuildUpStrategyNone"),
    (24, 1_702_379_875, "BypassPress"),
    (6, 1_869_829_494, "PlayForSetPiecesNone"),
    (6, 896_626_297, "PlayForSetPieces"),
    (18, 844_190_326, "HitEarlyCrosses"),
    (18, 1_364_668_513, "PatienceNone"),
    (18, 1_196_903_216, "WorkBallIntoBox"),
    (19, 946_684_999, "DribbleLess"),
    (19, 1_480_870_768, "DribblingNone"),
    (19, 1_313_559_094, "RunAtDefence"),
    (26, 1_817_334_343, "CrossingNone"),
    (26, 1_649_964_405, "FloatCrosses"),
    (26, 1_850_439_286, "WhippedCrosses"),
    (26, 542_589_235, "LowCrosses"),
    (27, 2_021_157_752, "ShotsFromDistanceStayPatient"),
    (27, 1_951_290_700, "ShotsFromDistanceNone"),
    (27, 1_799_907_952, "ShotsFromDistanceShootOnSight"),
    (29, 1_730_167_140, "GoalKicksShort"),
    (29, 1_248_478_788, "GoalKicksNone"),
    (29, 1_749_839_698, "GoalKicksLong"),
    (32, 1_466_265_977, "GoalkeeperUpForAttackingSetPiecesNone"),
    (32, 1_968_654_134, "GoalkeeperUpForAttackingSetPieces"),
];
fn normal_tactic_choice_supported(choice: &Value) -> bool {
    choice["instruction"]["phase"] == "inPossession"
        && NORMAL_TACTIC_CHOICES.iter().any(|(instruction, id, key)| {
            choice["instruction"]["instructionId"].as_i64() == Some(*instruction)
                && choice["optionId"].as_u64() == Some(*id)
                && choice["optionKey"].as_str() == Some(*key)
        })
}
fn normal_tactic_draft_supported(draft: &Value) -> bool {
    draft["changes"]
        .as_array()
        .is_some_and(|changes| changes.len() == 1 && normal_tactic_choice_supported(&changes[0]))
}
fn normal_tactic_group_key(instruction: i64) -> Option<&'static str> {
    match instruction {
        1 => Some("PassingDirectness"),
        4 => Some("TeamWidth"),
        5 => Some("CreativeFreedom"),
        6 => Some("PlayForSetPieces"),
        7 => Some("TimeWasting"),
        18 => Some("Patience"),
        19 => Some("Dribbling"),
        20 => Some("PassReception"),
        21 => Some("Tempo"),
        24 => Some("BuildUpStrategy"),
        26 => Some("CrossingStyle"),
        27 => Some("ShotsFromDistance"),
        29 => Some("GoalKicks"),
        32 => Some("GoalkeeperUpForAttackingSetPieces"),
        _ => None,
    }
}
/// This gate admits only a draft/preview request from the actually loaded
/// complete association. It never grants runtime selectability or write
/// authority; Apply still needs the separate current native plan's evidence.
fn normal_tactic_loaded_choice_supported(catalog: &Value, choice: &Value) -> bool {
    if !normal_tactic_choice_supported(choice) || catalog["state"] != "observed" {
        return false;
    }
    let Some(id) = choice["instruction"]["instructionId"].as_i64() else {
        return false;
    };
    let Some(group_key) = normal_tactic_group_key(id) else {
        return false;
    };
    let Some(phase) = choice["instruction"]["phaseId"]
        .as_u64()
        .filter(|phase| *phase <= 12)
    else {
        return false;
    };
    let Some(rows) = catalog["observed"]["associations"]
        .as_array()
        .filter(|rows| rows.len() <= 256)
    else {
        return false;
    };
    let mut matching = rows
        .iter()
        .filter(|row| row["instruction"]["nativeValue"].as_i64() == Some(id));
    let Some(association) = matching.next() else {
        return false;
    };
    if matching.next().is_some()
        || association["instruction"]["key"] != group_key
        || association["phase"]["nativeValue"].as_u64() != Some(phase)
        || (!association["currentSelectable"].is_null()
            && association["currentSelectable"].as_bool() != Some(true))
    {
        return false;
    }
    let expected = NORMAL_TACTIC_CHOICES
        .iter()
        .filter(|(group, _, _)| *group == id)
        .count();
    let Some(options) = association["options"]
        .as_array()
        .filter(|options| options.len() == expected)
    else {
        return false;
    };
    let mut seen = HashSet::new();
    options.iter().all(|option| {
        let Some(option_id) = option["nativeValue"].as_u64() else {
            return false;
        };
        let Some(key) = option["key"].as_str() else {
            return false;
        };
        seen.insert(option_id) && NORMAL_TACTIC_CHOICES.contains(&(id, option_id, key))
    })
}
fn normal_tactic_loaded_draft_supported(catalog: &Value, draft: &Value) -> bool {
    normal_tactic_draft_supported(draft)
        && normal_tactic_loaded_choice_supported(catalog, &draft["changes"][0])
}
fn normal_tactic_blocker_label(key: &str) -> &'static str {
    match key {
        "activeOwnerAndSlot" => "Kayıtlı takım ve taktik slotu henüz doğrulanamadı.",
        "bothPhasesObserved" => "Taktiğin gerekli oyun fazları tam okunamadı.",
        "normalPayload" => "Oyunun olağan taktik uygulama yolu hazır değil.",
        "nativeOptionOrder" => "Gerçek oyun seçeneklerinin sırası doğrulanamadı.",
        "selectableNow" => "Bu seçenek şu anda oyun tarafından kullanılabilir olarak doğrulanmadı.",
        "completeAffectedState" => "Etkilenen taktik verilerinin tamamı okunamadı.",
        "explicitNormalRestore" => "Normal geri alma yolu doğrulanamadı.",
        "runtimeValidated" => "Canlı taktik bağlantısı bu işlem için hazır değil.",
        _ => "Taktik uygulamasının gerekli doğrulamaları henüz tamamlanmadı.",
    }
}
fn normal_tactic_state_label(state: &str) -> &'static str {
    match state {
        "pending" => "Sonuç bekleniyor",
        "indeterminate" => "Sonuç belirsiz",
        "confirmed" => "Doğrulandı",
        "rejected" => "Uygulanmadı",
        "retired" => "Önceki çalışma alanı",
        "absent" => "Kabul edilmedi",
        _ => "Doğrulanamadı",
    }
}
fn normal_tactic_hex(value: &Value, size: usize) -> bool {
    value.as_str().is_some_and(|text| {
        text.len() == size
            && text
                .bytes()
                .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
    })
}
fn bounded_tactic_text(value: &Value, max: usize) -> bool {
    value
        .as_str()
        .is_some_and(|text| !text.trim().is_empty() && text.len() <= max)
}
fn validate_normal_tactic_proposal(value: &Value) -> Result<()> {
    let context = &value["context"];
    let choices = value["changes"]
        .as_array()
        .filter(|choices| !choices.is_empty() && choices.len() <= 16)
        .ok_or("Taktik önerisinin alan sayısı geçersiz.")?;
    if !normal_tactic_hex(&context["sessionId"], 32)
        || !normal_tactic_hex(&context["nativeContextId"], 64)
        || !normal_tactic_hex(&context["tacticId"], 64)
        || context["captureRevision"]
            .as_str()
            .is_none_or(|text| !valid_revision(text))
        || !context["teamId"]
            .as_u64()
            .is_some_and(|id| (1..=i32::MAX as u64).contains(&id))
        || context["slot"].as_u64().is_none_or(|slot| slot > 15)
        || (!context["careerId"].is_null() && !bounded_tactic_text(&context["careerId"], 128))
        || (!context["clubId"].is_null()
            && !context["clubId"]
                .as_u64()
                .is_some_and(|id| (1..=i32::MAX as u64).contains(&id)))
        || !bounded_tactic_text(&value["explanation"], 2048)
    {
        return Err("Taktiğin gerçek oyun bağlamı doğrulanamadı.".into());
    }
    let mut keys = HashSet::new();
    for choice in choices {
        let instruction = &choice["instruction"];
        if !matches!(
            instruction["phase"].as_str(),
            Some("inPossession" | "outOfPossession")
        ) || !instruction["instructionId"]
            .as_i64()
            .is_some_and(|id| (1..=32).contains(&id) && ![2, 13, 14].contains(&id))
            || instruction["phaseId"]
                .as_u64()
                .is_none_or(|phase| phase > 12)
            || choice["optionId"]
                .as_u64()
                .is_none_or(|id| id > i32::MAX as u64)
            || !bounded_tactic_text(&choice["optionKey"], 128)
            || !keys.insert(
                serde_json::to_string(instruction).map_err(|_| "Taktik kimliği hazırlanamadı.")?,
            )
        {
            return Err("Taktik önerisindeki gerçek seçenek kimliği geçersiz.".into());
        }
    }
    Ok(())
}
fn validate_normal_tactic_preview(
    value: &Value,
    revision: &str,
    draft: &Value,
    policy: &Value,
) -> Result<()> {
    if serde_json::to_vec(value)
        .map_err(|_| "Taktik önizlemesi okunamadı.")?
        .len()
        > 24 * 1024
    {
        return Err("Taktik önizlemesi boyut sınırını aşıyor.".into());
    }
    validate_normal_tactic_proposal(&value["proposal"])?;
    let changes = value["changes"]
        .as_array()
        .ok_or("Taktik önizleme değişiklikleri eksik.")?;
    let blockers = value["blockers"]
        .as_array()
        .filter(|rows| rows.len() <= 32 && rows.iter().all(|text| bounded_tactic_text(text, 2048)))
        .ok_or("Taktik engelleri doğrulanamadı.")?;
    if !valid_revision(revision)
        || value["proposal"]["context"]["captureRevision"] != revision
        || value["proposal"]["changes"] != draft["changes"]
        || value["proposal"]["explanation"] != draft["explanation"]
        || value["normalGameAction"] != true
        || value["writeEnabled"].as_bool().is_none()
        || value["policyRevision"].as_u64().is_none()
        || value["policyRevision"] != policy["revision"]
        || !normal_tactic_hex(&value["guard"], 64)
        || value["targetScope"] != "currentStoredTeamSlot"
        || value["supportedSubset"] != "noApplicableSetPieceHistory"
        || value["undoScope"] != "authoredTacticSettingsOnly"
        || !bounded_tactic_text(&value["workflowNote"], 1024)
        || changes.len() != draft["changes"].as_array().map_or(0, Vec::len)
        || (value["writeEnabled"] == true && !blockers.is_empty())
        || !normal_tactic_draft_supported(draft)
    {
        return Err(
            "Normal taktik önizlemesi güncel taslak veya bilgi tercihleriyle eşleşmiyor.".into(),
        );
    }
    for (change, choice) in changes
        .iter()
        .zip(draft["changes"].as_array().into_iter().flatten())
    {
        if change["after"] != *choice
            || !normal_tactic_choice_supported(&change["before"])
            || !normal_tactic_choice_supported(&change["after"])
            || change["instruction"] != choice["instruction"]
            || change["before"]["instruction"] != choice["instruction"]
            || !bounded_tactic_text(&change["instructionLabel"], 512)
            || !bounded_tactic_text(&change["optionLabel"], 512)
        {
            return Err("Taktik önizlemesinde kısmi veya farklı talimat bulundu.".into());
        }
    }
    Ok(())
}
fn validate_normal_tactic_entry(entry: &Value) -> Result<()> {
    if !normal_tactic_hex(&entry["operationId"], 32)
        || !matches!(entry["direction"].as_str(), Some("apply" | "undo"))
        || !matches!(
            entry["state"].as_str(),
            Some("pending" | "indeterminate" | "confirmed" | "rejected")
        )
        || (entry["direction"] == "undo" && !normal_tactic_hex(&entry["undoOf"], 32))
        || (entry["direction"] == "apply" && !entry["undoOf"].is_null())
    {
        return Err("Normal taktik işlem kaydı doğrulanamadı.".into());
    }
    validate_normal_tactic_proposal(&entry["proposal"])?;
    if !entry["undo"].is_null()
        && (!normal_tactic_hex(&entry["undo"]["operationId"], 32)
            || entry["undo"]["operationId"] != entry["operationId"]
            || entry["undo"]["captureRevision"]
                .as_str()
                .is_none_or(|text| !valid_revision(text)))
    {
        return Err("Normal taktik geri alma onayı geçersiz.".into());
    }
    Ok(())
}
fn validate_normal_tactic_journal(value: &Value) -> Result<()> {
    let rows = value
        .as_array()
        .filter(|rows| rows.len() <= 50)
        .ok_or("Taktik geçmişi sınırını aşıyor.")?;
    if serde_json::to_vec(value)
        .map_err(|_| "Taktik geçmişi okunamadı.")?
        .len()
        > 512 * 1024
    {
        return Err("Taktik geçmişi boyut sınırını aşıyor.".into());
    }
    let mut ids = HashSet::new();
    for entry in rows {
        validate_normal_tactic_entry(entry)?;
        if !ids.insert(entry["operationId"].as_str().unwrap_or("")) {
            return Err("Taktik geçmişinde yinelenen işlem var.".into());
        }
    }
    Ok(())
}
fn validate_normal_tactic_bound_outcome(
    value: &Value,
    pending: &PendingTactic,
    host: &str,
    current_host: Option<&str>,
) -> Result<()> {
    if host != pending.host || current_host != Some(host) {
        return Err("Bu işlem önceki oyun bağlantısına ait; eski komut yeniden gönderilmedi. Kurtarmak için FM27’yi tamamen kapatıp yeniden aç veya farklı bir kariyer yükle. Belirsiz işlem kaydı korunur; bağlantılar arasında sonuç onayı bu sürümde desteklenmiyor.".into());
    }
    validate_normal_tactic_outcome(value, pending)
}
fn validate_normal_tactic_outcome(value: &Value, pending: &PendingTactic) -> Result<()> {
    if serde_json::to_vec(value)
        .map_err(|_| "Taktik durumu okunamadı.")?
        .len()
        > 32 * 1024
        || value["operationId"] != pending.id
        || value["sealed"] != true
        || !matches!(
            value["state"].as_str(),
            Some("pending" | "indeterminate" | "confirmed" | "rejected" | "retired" | "absent")
        )
    {
        return Err("Taktik durum onayı beklenen işlemle eşleşmiyor.".into());
    }
    if matches!(value["state"].as_str(), Some("absent" | "retired")) {
        if !value["entry"].is_null() {
            return Err("Kapatılmış taktik işlemi eski içerik taşıyor.".into());
        }
    } else {
        let entry = &value["entry"];
        validate_normal_tactic_entry(entry)?;
        if entry["operationId"] != pending.id
            || entry["state"] != value["state"]
            || entry["direction"] != pending.direction
            || entry["undoOf"].as_str() != pending.undo_of.as_deref()
        {
            return Err("Taktik işlem sonucu farklı bir isteğe ait.".into());
        }
    }
    let refresh = &value["refresh"];
    if !refresh.is_null() {
        if refresh["sameWorkspace"].as_bool().is_none()
            || !bounded_tactic_text(&refresh["message"], 2048)
            || !matches!(refresh["state"].as_str(), Some("refreshed" | "required"))
        {
            return Err("Taktik sonrası yenileme sonucu geçersiz.".into());
        }
        if refresh["state"] == "refreshed" {
            if refresh["capturedAt"].as_str().is_none_or(|date| {
                date.len() > 64 || chrono::DateTime::parse_from_rfc3339(date).is_err()
            }) || refresh["rosterRevision"]
                .as_str()
                .is_none_or(|revision| !valid_revision(revision))
            {
                return Err("Taktik sonrası yeni veri sürümü doğrulanamadı.".into());
            }
        } else if !refresh["capturedAt"].is_null() || !refresh["rosterRevision"].is_null() {
            return Err("Yenilenemeyen taktik görünümü eski sürüm taşıyor.".into());
        }
    }
    Ok(())
}
fn workspace_event_allowed(verified: bool, screen: Screen, event: usize) -> bool {
    verified
        || matches!(event, 1602 | 1607 | 2324 | 2325)
        || screen == Screen::Drafts
        || event == 19
        || event == 6
        || (screen == Screen::Settings && matches!(event, 1 | 7 | 1300..=1306))
        || (screen == Screen::Help && matches!(event, 1 | 7))
}
fn enum_image_for(enum_name: &str) -> &'static str {
    if enum_name == "TextAnchor" {
        "UnityEngine.TextRenderingModule.dll"
    } else {
        UI_IMAGE
    }
}

fn should_descend_host_element(main: bool, name: &str, navigation_branch: bool) -> bool {
    !(main && name == "MenuBody" && !navigation_branch)
}

fn valid_report_date(value: &str) -> bool {
    value.len() == 10
        && chrono::NaiveDate::parse_from_str(value, "%Y-%m-%d")
            .is_ok_and(|date| date.format("%Y-%m-%d").to_string() == value)
}
fn valid_report_name(value: &Value) -> bool {
    value.as_str().is_some_and(|text| {
        !text.trim().is_empty()
            && text.len() <= 120
            && text.chars().count() <= 60
            && !text.chars().any(char::is_control)
    })
}
fn validate_report_recovery(value: &Value, expected: u64) -> Result<()> {
    let current = value["currentRevision"].as_u64();
    let proof = match value["state"].as_str() {
        Some("changed") => {
            current.is_some_and(|current| current > expected && current < i64::MAX as u64)
        }
        Some("sealed") => current.is_some_and(|current| {
            Some(current) == expected.checked_add(1) && current < i64::MAX as u64
        }),
        Some("absent") => value["currentRevision"].is_null(),
        _ => false,
    };
    if value["resolved"] != true || value["needsRefresh"] != true || !proof {
        return Err("Önceki rapor isteğinin kapatıldığı doğrulanamadı.".into());
    }
    Ok(())
}
fn validate_report_workspace(value: &Value, revision: &str) -> Result<()> {
    let tasks = value["tasks"]
        .as_array()
        .filter(|tasks| tasks.len() <= 16)
        .ok_or("Rapor görevleri boyut sınırını aşıyor.")?;
    let reports = value["reports"]
        .as_array()
        .filter(|reports| reports.len() <= 10)
        .ok_or("Rapor sayfası boyut sınırını aşıyor.")?;
    let total = value["totalReports"]
        .as_u64()
        .filter(|count| *count <= 32)
        .ok_or("Rapor sayısı doğrulanamadı.")?;
    let offset = value["offset"]
        .as_u64()
        .filter(|offset| *offset <= 30 && offset.is_multiple_of(10))
        .ok_or("Rapor sayfası doğrulanamadı.")?;
    if value["rosterRevision"] != revision
        || value["pageSize"] != 10
        || value["maxTasks"] != 16
        || value["periodicReady"].as_bool().is_none()
        || reports.len() as u64 > total.saturating_sub(offset)
        || value["statusNote"]
            .as_str()
            .is_none_or(|note| note.len() > 2048)
    {
        return Err("Rapor çalışma alanı güncel ve sınırlı olarak doğrulanamadı.".into());
    }
    let mut task_ids = HashSet::new();
    for task in tasks {
        let id = task["id"]
            .as_str()
            .filter(|id| valid_batch_id(id))
            .ok_or("Rapor görevi kimliği doğrulanamadı.")?;
        if !task_ids.insert(id)
            || !valid_report_name(&task["name"])
            || ReportKindUi::parse(&task["kind"]).is_err()
            || task["revision"]
                .as_u64()
                .is_none_or(|revision| revision == 0 || revision >= i64::MAX as u64)
            || task["intervalDays"]
                .as_u64()
                .is_none_or(|days| ![1, 7, 30].contains(&days))
            || task["enabled"].as_bool().is_none()
            || task["clockBehind"].as_bool().is_none()
            || ["lastGameDate", "nextGameDate"].iter().any(|field| {
                !task[*field].is_null()
                    && task[*field]
                        .as_str()
                        .is_none_or(|date| !valid_report_date(date))
            })
        {
            return Err("Rapor görevinin ayarları doğrulanamadı.".into());
        }
    }
    let mut report_ids = HashSet::new();
    for report in reports {
        let id = report["id"]
            .as_str()
            .filter(|id| valid_batch_id(id))
            .ok_or("Kaydedilmiş rapor kimliği doğrulanamadı.")?;
        if !report_ids.insert(id)
            || report["taskId"]
                .as_str()
                .is_none_or(|id| !valid_batch_id(id))
            || !valid_report_name(&report["taskName"])
            || ReportKindUi::parse(&report["kind"]).is_err()
            || report["gameDate"]
                .as_str()
                .is_none_or(|date| !valid_report_date(date))
        {
            return Err("Kaydedilmiş rapor başlığı doğrulanamadı.".into());
        }
    }
    let selected = &value["selected"];
    if selected.is_null() != value["selectedId"].is_null()
        || (!value["selectedId"].is_null()
            && value["selectedId"]
                .as_str()
                .is_none_or(|id| !valid_batch_id(id)))
    {
        return Err("Seçili rapor eşleşmiyor.".into());
    }
    if !selected.is_null() {
        let players = selected["players"]
            .as_array()
            .filter(|players| players.len() <= 20)
            .ok_or("Rapor oyuncu listesi boyut sınırını aşıyor.")?;
        if !valid_report_name(&selected["taskName"])
            || ReportKindUi::parse(&selected["kind"]).is_err()
            || selected["gameDate"]
                .as_str()
                .is_none_or(|date| !valid_report_date(date))
            || selected["club"]
                .as_str()
                .is_none_or(|text| text.len() > 400)
            || selected["observedAt"].as_str().is_none_or(|date| {
                date.len() > 64 || chrono::DateTime::parse_from_rfc3339(date).is_err()
            })
            || selected["rosterRevision"].as_str().is_none_or(|revision| {
                revision.is_empty()
                    || revision.len() > 512
                    || revision.chars().any(char::is_control)
            })
            || !matches!(
                selected["source"].as_str(),
                Some("live" | "demo" | "manual")
            )
            || selected["omittedPlayers"]
                .as_u64()
                .is_none_or(|count| count > 5000)
            || selected["summary"].as_array().is_none_or(|summary| {
                summary.len() > 20
                    || summary
                        .iter()
                        .any(|line| line.as_str().is_none_or(|text| text.len() > 1024))
            })
        {
            return Err("Seçili raporun tarihi veya gözlem içeriği doğrulanamadı.".into());
        }
        let mut ids = HashSet::new();
        for player in players {
            let id = player["playerId"]
                .as_u64()
                .filter(|id| *id > 0 && *id <= i32::MAX as u64)
                .ok_or("Rapor oyuncusu kimliği doğrulanamadı.")?;
            if !ids.insert(id)
                || player["name"]
                    .as_str()
                    .is_none_or(|text| text.is_empty() || text.len() > 400)
                || player["note"].as_str().is_none_or(|text| text.len() > 1024)
            {
                return Err("Rapor oyuncusunun gözlem bilgisi doğrulanamadı.".into());
            }
        }
        if let Some(row) = reports.iter().find(|row| row["id"] == value["selectedId"]) {
            if row["gameDate"] != selected["gameDate"]
                || row["kind"] != selected["kind"]
                || row["taskName"] != selected["taskName"]
            {
                return Err("Rapor başlığı seçili içerikle eşleşmiyor.".into());
            }
        }
    }
    Ok(())
}
fn validate_ai_edit_review(value: &Value, revision: &str, policy: &Value) -> Result<()> {
    let plan = &value["plan"];
    if value["writeEnabled"] != false
        || value["requiresInspection"] != true
        || plan["requiresInspection"] != true
        || plan["rosterRevision"] != revision
        || plan["policyRevision"] != policy["revision"]
        || policy["editorEnabled"] != true
        || value["explanation"]
            .as_str()
            .is_none_or(|text| text.trim().is_empty() || text.len() > 2048)
    {
        return Err("AI editör önizlemesi güncel ve kapalı bir plan olarak doğrulanamadı.".into());
    }
    let items = plan["items"]
        .as_array()
        .filter(|items| !items.is_empty() && items.len() <= 16)
        .ok_or("AI planı en fazla 16 alan içermeli.")?;
    let mut seen = HashSet::new();
    for item in items {
        let uid = item["playerId"]
            .as_u64()
            .filter(|uid| *uid > 0 && *uid <= i32::MAX as u64)
            .ok_or("AI hedef oyuncusu doğrulanamadı.")?;
        let field = item["field"]
            .as_str()
            .filter(|field| State::template_fields().contains(field))
            .ok_or("AI planı desteklenmeyen bir alan içeriyor.")?;
        if !seen.insert((uid, field))
            || (private_edit(field) && policy["hiddenInformation"] != true)
            || item["playerName"].as_str().is_none_or(|text| {
                text.trim().is_empty() || text.len() > 800 || text.chars().any(char::is_control)
            })
            || !matches!(
                item["observation"].as_str(),
                Some("change" | "unchanged" | "unobserved")
            )
        {
            return Err("AI planındaki hedefler, alanlar veya bilgi izni doğrulanamadı.".into());
        }
        let unit = State::template_unit(field)?;
        let after = &item["after"];
        if after["unit"] != unit || after.as_object().is_none_or(|object| object.len() != 2) {
            return Err("AI önerisinin değer birimi doğrulanamadı.".into());
        }
        match unit {
            "boolean" if after["value"].as_bool().is_none() => {
                return Err("AI önerisi açık / kapalı olmalı.".into());
            }
            "calendarDate" => validate_contract_target(field, &after["value"], None)?,
            "ability"
                if !after["value"]
                    .as_u64()
                    .is_some_and(|value| (1..=200).contains(&value)) =>
            {
                return Err("AI yetenek önerisi 1–200 olmalı.".into());
            }
            "attribute" | "positionProficiency"
                if !after["value"]
                    .as_u64()
                    .is_some_and(|value| (1..=20).contains(&value)) =>
            {
                return Err("AI alan önerisi 1–20 olmalı.".into());
            }
            "conditionPercent"
                if !after["value"]
                    .as_u64()
                    .is_some_and(|value| (1..=100).contains(&value)) =>
            {
                return Err("AI kondisyon önerisi 1–100 olmalı.".into());
            }
            "reputation"
                if !after["value"]
                    .as_u64()
                    .is_some_and(|value| (1..=10000).contains(&value)) =>
            {
                return Err("AI itibar önerisi 1–10000 olmalı.".into());
            }
            "boolean" => {}
            _ if after["value"].as_i64().is_none() => {
                return Err("AI önerisi tam sayı olmalı.".into());
            }
            _ => {}
        }
        validate_special_target(unit, &after["value"])?;
        validate_contract_target(field, &after["value"], None)?;
        if !item["before"].is_null()
            && (item["before"]["unit"] != unit
                || item["before"]
                    .as_object()
                    .is_none_or(|object| object.len() != 2))
        {
            return Err("AI planının başlangıç gözlemi farklı birimde.".into());
        }
        if !item["before"].is_null() {
            let before = &item["before"]["value"];
            let valid = match unit {
                "boolean" => before.as_bool().is_some(),
                "calendarDate" => before.as_str().is_some_and(valid_calendar_date),
                _ => before.as_i64().is_some(),
            };
            if !valid {
                return Err("AI planının başlangıç gözlemi kapalı değer biçiminde değil.".into());
            }
        }
    }
    if plan["warnings"].as_array().is_none_or(|warnings| {
        warnings.len() > 32
            || warnings
                .iter()
                .any(|warning| warning.as_str().is_none_or(|text| text.len() > 4096))
    }) {
        return Err("AI planının uyarıları doğrulanamadı.".into());
    }
    Ok(())
}
fn player_copy_text(
    roster: &Roster,
    detail: &Value,
    selected: Option<u64>,
    kind: CopyPlayerValue,
) -> Result<(u64, String)> {
    let revision = roster.summary["rosterRevision"]
        .as_str()
        .filter(|value| valid_revision(value))
        .ok_or("Güncel kadro doğrulanamadı.")?;
    if detail["rosterRevision"].as_str() != Some(revision) {
        return Err("Oyuncu profili kadroyla eşleşmiyor; profili yeniden aç.".into());
    }
    let uid = selected
        .filter(|uid| *uid > 0 && *uid <= i32::MAX as u64)
        .ok_or("Önce bir oyuncu profili aç.")?;
    let player = roster
        .players
        .iter()
        .find(|player| player["id"].as_u64() == Some(uid))
        .ok_or("Oyuncu güncel kadroda bulunamadı.")?;
    let profile = &detail["detail"]["player"];
    if profile["id"].as_u64() != Some(uid) {
        return Err("Seçili oyuncu profili değişti; profili yeniden aç.".into());
    }
    let text = match kind {
        CopyPlayerValue::Id => uid.to_string(),
        CopyPlayerValue::Name => {
            let name = profile["name"]
                .as_str()
                .filter(|name| {
                    !name.trim().is_empty()
                        && name.len() <= 200
                        && !name.chars().any(char::is_control)
                })
                .ok_or("Oyuncunun adı okunamadı.")?;
            if player["name"].as_str() != Some(name) {
                return Err("Oyuncu adı güncel kadroyla eşleşmiyor; profili yeniden aç.".into());
            }
            name.to_owned()
        }
    };
    Ok((uid, text))
}
fn display_value(value: &Value) -> String {
    if value.is_null() {
        "Bilinmiyor".into()
    } else if let Some(text) = value.as_str() {
        text.into()
    } else {
        value.to_string()
    }
}
fn appearance_scale_value(scale: f32) -> f64 {
    // Serialize the finite backend value, never f32's expanded decimal.
    if scale == 1.15 {
        1.15
    } else if scale == 1.3 {
        1.3
    } else {
        1.0
    }
}
fn display_edit_scalar(unit: &str, value: &Value) -> String {
    if unit == "boolean" {
        preferred_move_state(value.as_bool()).into()
    } else if unit == "moraleLevel" && value.as_u64() == Some(0) {
        "0 · düzenlenemez".into()
    } else if unit == "facilityLevel" && matches!(value.as_i64(), Some(-1 | 0)) {
        "Varsayılan / düzenlemeye uygun değil".into()
    } else if unit == "centimetres" && value.as_u64() == Some(0) {
        "Bilinmiyor".into()
    } else {
        display_value(value)
    }
}
fn valid_calendar_date(text: &str) -> bool {
    let bytes = text.as_bytes();
    if bytes.len() != 10
        || bytes[4] != b'-'
        || bytes[7] != b'-'
        || bytes
            .iter()
            .enumerate()
            .any(|(index, byte)| !matches!(index, 4 | 7) && !byte.is_ascii_digit())
    {
        return false;
    }
    let Ok(year) = text[..4].parse::<u32>() else {
        return false;
    };
    let Ok(month) = text[5..7].parse::<u32>() else {
        return false;
    };
    let Ok(day) = text[8..].parse::<u32>() else {
        return false;
    };
    if !(1901..=9999).contains(&year) || !(1..=12).contains(&month) {
        return false;
    }
    let days = match month {
        4 | 6 | 9 | 11 => 30,
        2 => {
            if year % 4 == 0 && (year % 100 != 0 || year % 400 == 0) {
                29
            } else {
                28
            }
        }
        _ => 31,
    };
    (1..=days).contains(&day)
}
fn parse_edit_input(unit: &str, raw: &str) -> Result<Value> {
    let text = raw.trim();
    match unit {
        "boolean" => match text {
            "açık" | "true" => Ok(json!(true)),
            "kapalı" | "false" => Ok(json!(false)),
            _ => Err("açık veya kapalı yaz.".into()),
        },
        "calendarDate" => {
            if valid_calendar_date(text) {
                Ok(json!(text))
            } else {
                Err(
                    "Tarihi YYYY-MM-DD biçiminde, 1901–9999 arasında geçerli bir gün olarak yaz."
                        .into(),
                )
            }
        }
        _ => text
            .parse::<i64>()
            .map(|value| json!(value))
            .map_err(|_| "Yeni değer tam sayı olmalı.".into()),
    }
}
fn validate_contract_target(field: &str, value: &Value, inspection: Option<&Value>) -> Result<()> {
    if field == "playerWeeklyWage" && !value.as_u64().is_some_and(|n| (1..=1_000_000).contains(&n))
    {
        return Err("Yeni oyuncu maaşı haftalık 1–1.000.000 GBP arasında tam sayı olmalı.".into());
    }
    if field == "contractEndDate" {
        let target = value
            .as_str()
            .filter(|text| valid_calendar_date(text))
            .ok_or("Sözleşme bitiş tarihi geçerli bir YYYY-MM-DD tarihi olmalı.")?;
        if let Some(inspection) = inspection {
            let minimum = inspection["minimumCalendarDate"]
                .as_str()
                .filter(|text| valid_calendar_date(text))
                .ok_or(
                    "En erken sözleşme tarihi güncel oyundan doğrulanamadı; alanı yeniden incele.",
                )?;
            if target < minimum {
                return Err(format!(
                    "Sözleşme bitiş tarihi {minimum} tarihinden önce olamaz. Alanı yeniden inceleyerek güncel alt sınırı kontrol et."
                ));
            }
        }
    }
    Ok(())
}
fn validate_special_target(unit: &str, value: &Value) -> Result<()> {
    match unit {
        "moraleLevel" if !value.as_u64().is_some_and(|n| (1..=20).contains(&n)) => {
            Err("Yeni moral seviyesi 1–20 arasında tam sayı olmalı; 0 düzenlenmez.".into())
        }
        "sharpnessPercent" if !value.as_u64().is_some_and(|n| (1..=100).contains(&n)) => {
            Err("Yeni maç hazırlığı 1–100 arasında tam yüzde olmalı; 0 yazılmaz.".into())
        }
        "fatigue" if !value.as_i64().is_some_and(|n| (-500..=1000).contains(&n)) => {
            Err("Yeni yorgunluk −500–1000 arasında tam sayı olmalı; 0 geçerlidir.".into())
        }
        "centimetres" if !value.as_u64().is_some_and(|n| (150..=212).contains(&n)) => {
            Err("Yeni boy 150–212 cm arasında tam sayı olmalı.".into())
        }
        "facilityLevel" if !value.as_u64().is_some_and(|n| (1..=20).contains(&n)) => Err(
            "Yeni kulüp seviyesi 1–20 arasında tam sayı olmalı; varsayılan −1/0 yazılmaz.".into(),
        ),
        _ => Ok(()),
    }
}
/// Display only a label joined against the authenticated real catalogue.
/// A stored selection does not promote an observed UI candidate to active state.
fn stored_tempo_label(snapshot: &Value, catalog: &Value) -> Option<(u64, String)> {
    let stored = &snapshot["stored"];
    let fingerprint = snapshot["contextFingerprint"].as_str()?;
    if stored["state"] != "observedStoredSelection"
        || stored["writeEnabled"] != false
        || stored["contextFingerprint"].as_str()? != fingerprint
        || catalog["state"] != "observed"
        || catalog["observed"]["contextFingerprint"].as_str()? != fingerprint
    {
        return None;
    }
    let slot = stored["slot"].as_u64().filter(|slot| *slot <= 2)?;
    let tempo = &stored["tempo"];
    let association = catalog["observed"]["associations"]
        .as_array()?
        .iter()
        .find(|row| {
            row["instruction"]["nativeValue"] == tempo["instruction"]["instructionId"]
                && row["phase"]["nativeValue"] == tempo["instruction"]["phaseId"]
        })?;
    let option = association["options"]
        .as_array()?
        .iter()
        .find(|row| row["key"] == tempo["optionKey"] && row["nativeValue"] == tempo["optionId"])?;
    let label = option["label"]
        .as_str()
        .filter(|text| !text.is_empty() && text.len() <= 512)?;
    Some((slot + 1, label.to_owned()))
}
fn cycle_choice(query: &mut Value, key: &str, choices: &[&str]) {
    let index = choices
        .iter()
        .position(|choice| Some(*choice) == query[key].as_str())
        .unwrap_or(0);
    if !query.is_object() {
        *query = json!({});
    }
    let next = choices[(index + 1) % choices.len()];
    if next.is_empty() {
        query
            .as_object_mut()
            .expect("object established")
            .remove(key);
    } else {
        query[key] = json!(next);
    }
}
fn player_columns(player: &Value) -> [String; 6] {
    let number = |field: &str| {
        player[field]
            .as_u64()
            .map(|n| n.to_string())
            .unwrap_or_else(|| "—".into())
    };
    let positions = player["positions"]
        .as_array()
        .map(|p| {
            p.iter()
                .filter_map(Value::as_str)
                .collect::<Vec<_>>()
                .join(" / ")
        })
        .unwrap_or_default();
    [
        player["name"].as_str().unwrap_or("—").into(),
        positions,
        number("age"),
        number("currentAbility"),
        number("potentialAbility"),
        player["condition"]
            .as_u64()
            .map(|v| format!("%{v}"))
            .unwrap_or_else(|| "—".into()),
    ]
}

extern "C" fn tick(context: P) {
    let config = unsafe { Box::from_raw(context.cast::<Config>()) };
    let result = catch_unwind(AssertUnwindSafe(|| {
        STATE.with(|cell| -> Result<()> {
            let mut state = cell
                .try_borrow_mut()
                .map_err(|_| "Native page update is already active")?;
            if state.is_none() {
                *state = Some(State::new(&config)?);
            }
            let state = state.as_mut().ok_or("Native page unavailable")?;
            if let Err(error) = state.update(&config) {
                state.stage = "error".into();
                state.error = Some(error.clone());
                let _ = state.message(&error);
            }
            state.publish();
            Ok(())
        })
    }));
    if !matches!(result, Ok(Ok(()))) {
        let error = match result {
            Ok(Err(error)) => error,
            _ => "Native page update interrupted".into(),
        };
        if let Ok(mut status) = STATUS.lock() {
            *status = Some(json!({"stage":"initializing","error":error}));
        }
    }
    unsafe {
        dispatch_after_f(
            dispatch_time(0, 200_000_000),
            ptr::addr_of!(_dispatch_main_q).cast_mut().cast(),
            Box::into_raw(config).cast(),
            tick,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn report_uncertainty_requires_monotonic_seal_or_conclusive_absence() {
        for value in [
            json!({"resolved":true,"needsRefresh":true,"state":"sealed","currentRevision":8}),
            json!({"resolved":true,"needsRefresh":true,"state":"changed","currentRevision":9}),
            json!({"resolved":true,"needsRefresh":true,"state":"absent","currentRevision":null}),
        ] {
            assert!(validate_report_recovery(&value, 7).is_ok());
        }
        for value in [
            json!({"resolved":true,"needsRefresh":true,"state":"sealed","currentRevision":7}),
            json!({"resolved":true,"needsRefresh":true,"state":"sealed","currentRevision":9}),
            json!({"resolved":true,"needsRefresh":true,"state":"changed","currentRevision":7}),
            json!({"resolved":true,"needsRefresh":true,"state":"absent","currentRevision":8}),
            json!({"resolved":true,"needsRefresh":false,"state":"absent","currentRevision":null}),
            json!({"state":"absent"}),
        ] {
            assert!(validate_report_recovery(&value, 7).is_err());
        }
    }
    #[test]
    fn reports_bind_historical_body_and_keep_live_manual_read_available() {
        let id = "00112233445566778899aabbccddeeff";
        let task = "112233445566778899aabbccddeeff00";
        let workspace = json!({"rosterRevision":"fixture:2","periodicReady":false,"tasks":[{"id":task,"revision":2,"name":"Kondisyon","kind":"fitness","intervalDays":7,"enabled":false,"lastGameDate":"2026-11-07","nextGameDate":null,"clockBehind":false}],"reports":[{"id":id,"taskId":task,"taskName":"Kondisyon","gameDate":"2026-11-07","kind":"fitness"}],"selectedId":id,"selected":{"kind":"fitness","taskName":"Kondisyon","club":"Galatasaray","gameDate":"2026-11-07","observedAt":"2026-11-07T12:30:00Z","rosterRevision":"fixture:1","source":"live","summary":["Gözlenen kondisyon."],"players":[{"playerId":1,"name":"Oyuncu","note":"Kondisyon: %80."}],"omittedPlayers":0},"offset":0,"totalReports":1,"pageSize":10,"maxTasks":16,"statusNote":"Kalıcı kariyer kimliği bilinmiyor; yalnız elle gözlem raporu."});
        assert!(validate_report_workspace(&workspace, "fixture:2").is_ok());
        let mut manual = workspace.clone();
        manual["selected"]["source"] = json!("manual");
        assert!(validate_report_workspace(&manual, "fixture:2").is_ok());
        manual["selected"]["source"] = json!("csv");
        assert!(validate_report_workspace(&manual, "fixture:2").is_err());
        assert!(validate_report_workspace(&workspace, "fixture:3").is_err());
        let mut bad = workspace.clone();
        bad["selected"]["gameDate"] = json!("2026-11-06");
        assert!(validate_report_workspace(&bad, "fixture:2").is_err());
        bad = workspace.clone();
        bad["selected"]["kind"] = json!("squadSummary");
        assert!(validate_report_workspace(&bad, "fixture:2").is_err());
        bad = workspace.clone();
        bad["periodicReady"] = Value::Null;
        assert!(validate_report_workspace(&bad, "fixture:2").is_err());
        bad = workspace;
        bad["selected"]["players"]
            .as_array_mut()
            .unwrap()
            .push(json!({"playerId":1,"name":"Other","note":"Duplicate"}));
        assert!(validate_report_workspace(&bad, "fixture:2").is_err());
    }
    #[test]
    fn full_file_preview_is_paged_without_weakening_total_digest_or_scope_guards() {
        let rows:Vec<_>=(1..=25u32).map(|id|json!({"playerId":id,"sourceName":format!("Player {id}"),"currentName":format!("Player {id}"),"state":"matched"})).collect();
        let preview = json!({"scope":"currentRoster","rosterRevision":"fixture:1","name":"Full","total":5000,"matched":5000,"absent":0,"nameMismatch":0,"canImport":true,"requiresMatchedOnlyConfirmation":true,"maxBytes":3*1024*1024,"maxEntries":5000,"offset":250,"items":rows,"fileName":"FM27-Liste-20261108-123000-0123456789abcdef.json","sha256":"a".repeat(64),"byteCount":500000});
        assert!(validate_list_file_preview(&preview, "fixture:1").is_ok());
        let mut bad = preview.clone();
        bad["sha256"] = json!("bad");
        assert!(validate_list_file_preview(&bad, "fixture:1").is_err());
        bad = preview.clone();
        bad["fileName"] = json!("../other.json");
        assert!(validate_list_file_preview(&bad, "fixture:1").is_err());
        bad = preview.clone();
        bad["total"] = json!(5001);
        assert!(validate_list_file_preview(&bad, "fixture:1").is_err());
        assert!(validate_list_file_preview(&preview, "fixture:2").is_err());
    }
    #[test]
    fn sharpness_selector_is_public_percent_and_not_condition_or_snapshot_clone() {
        let field: fm27_core::edits::EditField =
            serde_json::from_value(json!(SHARPNESS_EDIT_FIELD)).unwrap();
        assert!(!private_edit(SHARPNESS_EDIT_FIELD));
        assert!(!fm27_core::policy::hidden_field(field));
        assert_eq!(
            State::template_unit(SHARPNESS_EDIT_FIELD).unwrap(),
            "sharpnessPercent"
        );
        assert_eq!(State::template_fields()[97], SHARPNESS_EDIT_FIELD);
        assert!(callback(299).is_ok());
        assert!(callback(797).is_ok());
        assert!(validate_special_target("sharpnessPercent", &json!(0)).is_err());
        assert!(validate_special_target("sharpnessPercent", &json!(1)).is_ok());
        assert!(validate_special_target("sharpnessPercent", &json!(100)).is_ok());
        assert!(validate_special_target("sharpnessPercent", &json!(101)).is_err());
    }
    #[test]
    fn calendar_editor_preserves_iso_strings_and_uses_the_fresh_minimum() {
        for date in ["1901-01-01", "2000-02-29", "2030-06-30", "9999-12-31"] {
            assert_eq!(parse_edit_input("calendarDate", date).unwrap(), json!(date));
        }
        for date in [
            "1900-01-01",
            "2100-02-29",
            "2030-02-30",
            "2030-6-30",
            "30.06.2030",
            "2030-06-30T00:00",
            "２０３０-06-30",
        ] {
            assert!(parse_edit_input("calendarDate", date).is_err());
        }
        let inspection = json!({"minimumCalendarDate":"2030-06-30"});
        assert!(validate_contract_target(
            "contractEndDate",
            &json!("2030-06-30"),
            Some(&inspection)
        )
        .is_ok());
        assert!(validate_contract_target(
            "contractEndDate",
            &json!("2030-06-29"),
            Some(&inspection)
        )
        .is_err());
        assert!(validate_contract_target(
            "contractEndDate",
            &json!("2030-07-01"),
            Some(&json!({}))
        )
        .is_err());
        assert!(validate_contract_target("contractEndDate", &json!(20300630), None).is_err());
        assert!(validate_contract_target("playerWeeklyWage", &json!(1), None).is_ok());
        assert!(validate_contract_target("playerWeeklyWage", &json!(1_000_000), None).is_ok());
        for value in [0, 1_000_001, -1] {
            assert!(validate_contract_target("playerWeeklyWage", &json!(value), None).is_err());
        }
        // The existing club budget uses the same unit but a different domain.
        assert!(validate_contract_target("clubWeeklyWageBudget", &json!(0), None).is_ok());
        for (index, key) in CONTRACT_EDIT_FIELDS.iter().enumerate() {
            let field: fm27_core::edits::EditField = serde_json::from_value(json!(key)).unwrap();
            assert!(private_edit(key));
            assert!(fm27_core::policy::hidden_field(field));
            assert!(!club_edit(key));
            assert!(callback(297 + index).is_ok());
        }
        assert_eq!(
            State::template_unit("contractEndDate").unwrap(),
            "calendarDate"
        );
        assert_eq!(
            State::template_unit("playerWeeklyWage").unwrap(),
            "weeklyWageGbp"
        );
    }
    #[test]
    fn private_quick_history_and_applied_query_are_purged_on_revocation() {
        let mut local = LocalWorkspace {
            quick_mode: true,
            ..Default::default()
        };
        local
            .fields
            .insert("quickQuery".into(), "hidden.professionalism>=15".into());
        local.quick_running = local.fields.get("quickQuery").cloned();
        local.quick_history = json!({"scope":"currentRoster","entries":[{"query":"hidden.professionalism>=15","private":true}]});
        local.search = json!({"players":[{"id":42}],"query":"hidden.professionalism>=15"});
        local.revoke_saved_filter_projection();
        assert!(!local.fields.contains_key("quickQuery"));
        assert!(local.quick_running.is_none());
        assert!(local.quick_history.is_null());
        assert!(local.search.is_null());
        let help =
            json!({"scope":"currentRoster","maxBytes":512,"maxTerms":24,"usage":[],"examples":[]});
        let private =
            json!({"scope":"currentRoster","entries":[{"query":"pa>=160","private":true}]});
        assert!(validate_quick_tools(&private, &help, false).is_err());
        assert!(validate_quick_tools(&private, &help, true).is_ok());
        assert!(validate_quick_query("name:fixture\npa>=160").is_err());
        assert!(validate_quick_query(&"ğ".repeat(257)).is_err());
    }
    #[test]
    fn clipboard_text_is_only_the_selected_current_profile_identity() {
        let roster = Roster {
            summary: json!({"rosterRevision":"fixture:1"}),
            players: vec![json!({"id":42,"name":"İlker Özcan"})],
        };
        let detail = json!({"rosterRevision":"fixture:1","detail":{"player":{"id":42,"name":"İlker Özcan"}}});
        assert_eq!(
            player_copy_text(&roster, &detail, Some(42), CopyPlayerValue::Name).unwrap(),
            (42, "İlker Özcan".into())
        );
        assert_eq!(
            player_copy_text(&roster, &detail, Some(42), CopyPlayerValue::Id).unwrap(),
            (42, "42".into())
        );
        assert!(player_copy_text(&roster, &detail, Some(43), CopyPlayerValue::Id).is_err());
        let mut stale = detail.clone();
        stale["rosterRevision"] = json!("fixture:2");
        assert!(player_copy_text(&roster, &stale, Some(42), CopyPlayerValue::Name).is_err());
        stale = detail.clone();
        stale["detail"]["player"]["id"] = json!(43);
        assert!(player_copy_text(&roster, &stale, Some(42), CopyPlayerValue::Id).is_err());
        stale = detail.clone();
        stale["detail"]["player"]["name"] = json!("Arbitrary text");
        assert!(player_copy_text(&roster, &stale, Some(42), CopyPlayerValue::Name).is_err());
        assert!(callback(97).is_ok());
        assert!(callback(98).is_ok());
    }
    #[test]
    fn unloaded_public_pages_open_without_admitting_clipboard_or_game_actions() {
        assert!(workspace_event_allowed(false, Screen::Home, 19));
        for event in [1, 7, 19] {
            assert!(workspace_event_allowed(false, Screen::Help, event));
        }
        for event in [8, 9, 15, 16, 20, 97, 98, 288, 290] {
            assert!(!workspace_event_allowed(false, Screen::Help, event));
            assert!(!workspace_event_allowed(false, Screen::Settings, event));
        }
        assert!(workspace_event_allowed(false, Screen::Home, 6));
        for event in 1300..=1306 {
            assert!(workspace_event_allowed(false, Screen::Settings, event));
            assert!(!workspace_event_allowed(false, Screen::Home, event));
            assert!(callback(event).is_ok());
        }
        assert!(callback(19).is_ok());
    }
    #[test]
    fn club_profile_fields_are_closed_hidden_club_targets_with_default_read_only_values() {
        assert_eq!(CLUB_PROFILE_EDIT_FIELDS.len(), 7);
        for (index, key) in CLUB_PROFILE_EDIT_FIELDS.iter().enumerate() {
            let field: fm27_core::edits::EditField = serde_json::from_value(json!(key)).unwrap();
            assert!(field.is_club());
            assert!(club_edit(key));
            assert!(private_edit(key));
            assert!(fm27_core::policy::hidden_field(field));
            assert!(callback(290 + index).is_ok());
            assert_eq!(
                State::template_unit(key).unwrap(),
                if *key == "clubReputation" {
                    "reputation"
                } else {
                    "facilityLevel"
                }
            );
        }
        for value in [-1, 0, 21] {
            assert!(validate_special_target("facilityLevel", &json!(value)).is_err());
        }
        for value in [1, 20] {
            assert!(validate_special_target("facilityLevel", &json!(value)).is_ok());
        }
        assert_eq!(
            display_edit_scalar("facilityLevel", &json!(-1)),
            "Varsayılan / düzenlemeye uygun değil"
        );
        assert_eq!(
            display_edit_scalar("facilityLevel", &json!(0)),
            "Varsayılan / düzenlemeye uygun değil"
        );
        assert_eq!(display_edit_scalar("facilityLevel", &json!(20)), "20");
        assert!(club_edit("clubBalance"));
        assert!(!club_edit("fatigue"));
    }
    #[test]
    fn health_values_preserve_signed_zero_and_uninitialized_height_boundaries() {
        assert!(private_edit("fatigue"));
        assert!(!private_edit("heightCm"));
        assert_eq!(State::template_unit("fatigue").unwrap(), "fatigue");
        assert_eq!(State::template_unit("heightCm").unwrap(), "centimetres");
        for value in [-500, -1, 0, 1000] {
            assert!(validate_special_target("fatigue", &json!(value)).is_ok());
        }
        for value in [-501, 1001] {
            assert!(validate_special_target("fatigue", &json!(value)).is_err());
        }
        for value in [0, 149, 213] {
            assert!(validate_special_target("centimetres", &json!(value)).is_err());
        }
        assert!(validate_special_target("centimetres", &json!(150)).is_ok());
        assert!(validate_special_target("centimetres", &json!(212)).is_ok());
        assert_eq!(display_edit_scalar("centimetres", &json!(0)), "Bilinmiyor");
        assert_eq!(display_edit_scalar("fatigue", &json!(0)), "0");
        assert!(callback(288).is_ok());
        assert!(callback(289).is_ok());
        let morale: fm27_core::edits::EditField =
            serde_json::from_value(json!(MORALE_EDIT_FIELD)).unwrap();
        assert!(private_edit(MORALE_EDIT_FIELD));
        assert!(fm27_core::policy::hidden_field(morale));
        assert_eq!(State::template_fields()[98], MORALE_EDIT_FIELD);
        assert_eq!(
            State::template_unit(MORALE_EDIT_FIELD).unwrap(),
            "moraleLevel"
        );
        assert_eq!(
            display_edit_scalar("moraleLevel", &json!(0)),
            "0 · düzenlenemez"
        );
        for value in [0, 21] {
            assert!(validate_special_target("moraleLevel", &json!(value)).is_err());
        }
        for value in [1, 20] {
            assert!(validate_special_target("moraleLevel", &json!(value)).is_ok());
        }
        assert!(callback(263).is_ok());
        assert!(callback(798).is_ok());
    }
    #[test]
    fn stored_tactic_label_requires_current_real_catalogue_association() {
        let mut snapshot = json!({"contextFingerprint":"a".repeat(64),"stored":{"state":"observedStoredSelection","contextFingerprint":"a".repeat(64),"slot":1,"writeEnabled":false,"tempo":{"instruction":{"instructionId":3,"phaseId":2},"optionId":42,"optionKey":"FixtureTempo"}}});
        let mut catalog = json!({"state":"observed","observed":{"contextFingerprint":"a".repeat(64),"associations":[{"instruction":{"nativeValue":3},"phase":{"nativeValue":2},"options":[{"nativeValue":42,"key":"FixtureTempo","label":"Gerçek oyun etiketi"}]}]}});
        assert_eq!(
            stored_tempo_label(&snapshot, &catalog),
            Some((2, "Gerçek oyun etiketi".into()))
        );
        catalog["observed"]["associations"][0]["options"][0]["key"] = json!("OtherKey");
        assert!(stored_tempo_label(&snapshot, &catalog).is_none());
        catalog["observed"]["associations"][0]["options"][0]["key"] = json!("FixtureTempo");
        snapshot["stored"]["contextFingerprint"] = json!("b".repeat(64));
        assert!(stored_tempo_label(&snapshot, &catalog).is_none());
        snapshot["stored"] = Value::Null;
        assert!(stored_tempo_label(&snapshot, &catalog).is_none());
    }
    #[test]
    fn filter_revocation_drops_private_form_identity_without_resetting_public_drafts_each_poll() {
        let mut local = LocalWorkspace::default();
        local
            .fields
            .insert("filterName".into(), "Private fixture".into());
        local.fields.insert("minCa".into(), "170".into());
        local.fields.insert("search".into(), "Fixture".into());
        local.filter_selected = Some("a".repeat(32));
        local.saved_running = local.filter_selected.clone();
        local.query = json!({"sort":"ability","attributes":[{"key":"consistency","hidden":true,"min":15},{"key":"pace","hidden":false,"min":12}]});
        local.revoke_private();
        local.revoke_saved_filter_projection();
        assert!(!local.fields.contains_key("filterName"));
        assert!(!local.fields.contains_key("minCa"));
        assert!(local.filter_selected.is_none());
        assert!(local.saved_running.is_none());
        assert_eq!(local.fields["search"], "Fixture");
        assert_eq!(local.query["sort"], "name");
        assert_eq!(local.query["attributes"].as_array().unwrap().len(), 1);
        local
            .fields
            .insert("filterName".into(), "Public draft".into());
        local.revoke_private();
        assert_eq!(local.fields["filterName"], "Public draft");
    }
    #[test]
    fn raw_reputation_editor_is_hidden_and_never_an_attribute_or_position() {
        for (index, key) in REPUTATION_EDIT_FIELDS.iter().enumerate() {
            let field: fm27_core::edits::EditField = serde_json::from_value(json!(key)).unwrap();
            assert!(field.is_reputation());
            assert!(!field.is_attribute());
            assert!(!field.is_position());
            assert!(private_edit(key));
            assert!(fm27_core::policy::hidden_field(field));
            assert_eq!(State::template_unit(key).unwrap(), "reputation");
            assert!(callback(284 + index).is_ok());
        }
    }
    #[test]
    fn position_fields_remain_distinct_public_and_in_the_closed_template_registry() {
        assert_eq!(POSITION_EDIT_FIELDS.len(), 14);
        let fields = State::template_fields();
        assert_eq!(fields.len(), 160);
        for (index, key) in POSITION_EDIT_FIELDS.iter().enumerate() {
            let field: fm27_core::edits::EditField = serde_json::from_value(json!(key)).unwrap();
            assert!(field.is_position());
            assert!(!field.is_attribute());
            assert!(!private_edit(key));
            assert_eq!(State::template_unit(key).unwrap(), "positionProficiency");
            assert!(callback(270 + index).is_ok());
        }
        for index in 0..99 {
            assert!(callback(700 + index).is_ok());
        }
        assert!(callback(799).is_err());
        assert_eq!(State::template_unit("positioning").unwrap(), "attribute");
    }
    #[test]
    fn template_staging_uses_only_fresh_inspected_context_and_preserves_conflict_boundaries() {
        let item = json!({"playerId":42,"playerName":"Fixture","field":"pace","before":{"unit":"attribute","value":14},"after":{"unit":"attribute","value":15}});
        let policy = json!({"revision":7,"editorEnabled":true,"hiddenInformation":false});
        let mut reviewed_item = item.clone();
        reviewed_item["observation"] = json!("change");
        let review = json!({"explanation":"Fixture only","plan":{"rosterRevision":"fixture:1","policyRevision":7,"items":[reviewed_item],"warnings":[],"requiresInspection":true},"writeEnabled":false,"requiresInspection":true});
        assert!(validate_ai_edit_review(&review, "fixture:1", &policy).is_ok());
        assert!(validate_ai_edit_review(&review, "fixture:2", &policy).is_err());
        let mut off = policy.clone();
        off["editorEnabled"] = json!(false);
        assert!(validate_ai_edit_review(&review, "fixture:1", &off).is_err());
        let mut private = review.clone();
        private["plan"]["items"][0]["field"] = json!("professionalism");
        assert!(validate_ai_edit_review(&private, "fixture:1", &policy).is_err());
        let mut direct = review.clone();
        direct["writeEnabled"] = json!(true);
        assert!(validate_ai_edit_review(&direct, "fixture:1", &policy).is_err());
        let inspection = json!({"playerId":42,"playerName":"Fixture","field":"pace","canEdit":true,"unit":"attribute","value":14,"message":"Fixture only","context":{"careerId":null,"sessionId":"a".repeat(32),"nativeContextId":"b".repeat(64),"captureRevision":"fixture:1","playerUid":42}});
        let request = prepared_template_request(&item, &inspection, &[])
            .unwrap()
            .unwrap();
        assert_eq!(request["context"], inspection["context"]);
        assert_eq!(
            request["expectedBefore"],
            json!({"unit":"attribute","value":14})
        );
        let mut moved = inspection.clone();
        moved["value"] = json!(13);
        assert!(prepared_template_request(&item, &moved, &[]).is_err());
        let mut unknown = item.clone();
        unknown["before"] = Value::Null;
        assert!(prepared_template_request(&unknown, &moved, &[])
            .unwrap()
            .is_some());
        let mut same = item.clone();
        same["after"] = same["before"].clone();
        assert!(prepared_template_request(&same, &inspection, &[])
            .unwrap()
            .is_none());
        let mut locked = inspection.clone();
        locked["canEdit"] = json!(false);
        assert!(prepared_template_request(&same, &locked, &[])
            .unwrap()
            .is_none());
        let mut malformed = locked;
        malformed["unit"] = json!("ability");
        assert!(prepared_template_request(&same, &malformed, &[]).is_err());

        let cart = vec![CartDraft {
            name: "Fixture".into(),
            request: request.clone(),
        }];
        assert!(prepared_template_request(&same, &inspection, &cart).is_err());
        assert_eq!(cart[0].request, request);
        let mut wrong = inspection.clone();
        wrong["context"]["playerUid"] = json!(43);
        assert!(prepared_template_request(&item, &wrong, &[]).is_err());
        let mut wrong = item;
        wrong["after"]["unit"] = json!("ability");
        assert!(prepared_template_request(&wrong, &inspection, &[]).is_err());
    }
    #[test]
    fn editor_fields_match_typed_model_and_private_permissions_exactly() {
        let expected: HashSet<_> = fm27_core::model::ATTRIBUTES
            .iter()
            .chain(fm27_core::model::HIDDEN_ATTRIBUTES)
            .copied()
            .collect();
        assert_eq!(EDIT_ATTRIBUTES.len(), 62);
        assert_eq!(
            EDIT_ATTRIBUTES.iter().copied().collect::<HashSet<_>>(),
            expected
        );
        for (index, key) in EDIT_ATTRIBUTES.iter().enumerate() {
            let field: fm27_core::edits::EditField = serde_json::from_value(json!(key)).unwrap();
            assert!(field.is_attribute());
            assert!(callback(200 + index).is_ok());
            assert_eq!(private_edit(key), fm27_core::policy::hidden_field(field));
        }
        assert!(callback(262).is_err());
    }
    #[test]
    fn only_exact_resume_binding_and_policy_restore_cached_views() {
        let policy =
            json!({"scope":"career:1","revision":3,"editorEnabled":true,"hiddenInformation":true});
        let summary = json!({"source":"live","capturedAt":"time:1","rosterRevision":"capture:1"});
        let value = json!({"connectionReady":true,"unchanged":true,"capturedAt":"time:1","rosterRevision":"capture:1","workspacePolicy":policy,"observationStatus":{"state":"ready","captureRevision":"capture:1","operationId":null}});
        assert_eq!(
            resume_decision(&value, Some(&summary), &policy).unwrap(),
            ResumeDecision::Restore
        );
        let off = json!({"scope":"career:1","revision":4,"editorEnabled":false,"hiddenInformation":false});
        let mut changed = value.clone();
        changed["workspacePolicy"] = off;
        assert_eq!(
            resume_decision(&changed, Some(&summary), &policy).unwrap(),
            ResumeDecision::Reproject
        );
        assert_eq!(
            resume_decision(&value, None, &policy).unwrap(),
            ResumeDecision::Reproject
        );
        for field in ["capturedAt", "rosterRevision"] {
            let mut changed = value.clone();
            changed[field] = json!("different");
            if field == "rosterRevision" {
                changed["observationStatus"]["captureRevision"] = json!("different");
            }
            assert_eq!(
                resume_decision(&changed, Some(&summary), &policy).unwrap(),
                ResumeDecision::Changed
            );
            changed[field] = Value::Null;
            assert!(resume_decision(&changed, Some(&summary), &policy).is_err());
        }
        let mut changed = value.clone();
        changed["unchanged"] = json!(false);
        assert_eq!(
            resume_decision(&changed, Some(&summary), &policy).unwrap(),
            ResumeDecision::Changed
        );
        changed["connectionReady"] = json!(false);
        assert_eq!(
            resume_decision(&changed, Some(&summary), &policy).unwrap(),
            ResumeDecision::Disconnected
        );
        // The decision reads cached identity without mutating the last view.
        assert_eq!(summary["rosterRevision"], "capture:1");
        assert_eq!(policy["hiddenInformation"], true);
    }
    #[test]
    fn authenticated_new_host_blocks_cached_permissions_and_late_old_host_reply() {
        let old = json!({"hostInstance":"old-proof","scope":"career:1","revision":30,"editorEnabled":true,"hiddenInformation":true});
        let new = json!({"hostInstance":"new-proof","scope":"career:1","revision":0,"editorEnabled":false,"hiddenInformation":false});
        let before = Instant::now();
        let after = before + Duration::from_millis(1);
        assert_eq!(
            policy_observation(&old, before, &new, after),
            PolicyObservation::NewHost
        );
        assert!(!policy_can_advance(&old, &new));
        assert_eq!(
            policy_observation(&new, after, &old, before),
            PolicyObservation::Stale
        );
        assert_eq!(
            policy_observation(&new, after, &new, after),
            PolicyObservation::Accept
        );
        assert!(!response_allowed(&old, &new));
    }
    #[test]
    fn late_policy_receipts_cannot_downgrade_authority_even_across_careers() {
        let on =
            json!({"scope":"career:1","revision":3,"editorEnabled":true,"hiddenInformation":true});
        let off = json!({"scope":"career:1","revision":4,"editorEnabled":false,"hiddenInformation":false});
        assert!(policy_can_advance(&on, &off));
        assert!(!policy_can_advance(&off, &on));
        assert!(policy_can_advance(&off, &off));
        let mut forged_same_revision = on.clone();
        forged_same_revision["revision"] = json!(4);
        assert!(!policy_can_advance(&off, &forged_same_revision));
        let new_career = json!({"scope":"career:2","revision":5,"editorEnabled":false,"hiddenInformation":false});
        assert!(policy_can_advance(&off, &new_career));
        assert!(!policy_can_advance(&new_career, &on));
        assert!(!policy_can_advance(&new_career, &off));
        assert!(!policy_can_advance(&Value::Null, &Value::Null));
        assert!(policy_can_advance(&Value::Null, &on));
    }
    #[test]
    fn undo_is_bound_to_the_confirmed_player_and_exact_capture() {
        let receipt = json!({"state":"confirmed","direction":"apply","operationId":"a".repeat(32),
            "request":{"field":"currentAbility","context":{"playerUid":41,"captureRevision":"capture:1"},
                "expectedBefore":{"unit":"ability","value":120},"requestedAfter":{"unit":"ability","value":121}},
            "undo":{"operationId":"a".repeat(32),"playerId":41,"captureRevision":"capture:2"},
            "refresh":{"state":"refreshed","rosterRevision":"capture:2"}});
        assert_eq!(receipt_revision(&receipt), Some("capture:1"));
        assert_eq!(receipt_projection_revision(&receipt), Some("capture:2"));
        let token = UndoToken::from_receipt(&receipt).unwrap();
        assert!(token.matches(Some(41), Some("capture:2")));
        assert!(!token.matches(Some(82), Some("capture:2")));
        assert!(!token.matches(Some(41), Some("capture:3")));
        assert!(!token.matches(None, Some("capture:2")));
        let mut redacted = receipt.clone();
        redacted["request"]
            .as_object_mut()
            .unwrap()
            .remove("expectedBefore");
        redacted["request"]
            .as_object_mut()
            .unwrap()
            .remove("requestedAfter");
        redacted["redacted"] = json!(true);
        assert!(UndoToken::from_receipt(&redacted)
            .unwrap()
            .matches(Some(41), Some("capture:2")));
        let mut uncertain = receipt;
        uncertain["state"] = json!("indeterminate");
        assert!(UndoToken::from_receipt(&uncertain).is_none());
    }
    #[test]
    fn policy_revocation_can_arrive_while_an_ordinary_request_is_still_waiting() {
        let old =
            json!({"scope":"fixture:1","revision":1,"editorEnabled":true,"hiddenInformation":true});
        let public = json!({"scope":"fixture:1","revision":2,"editorEnabled":false,"hiddenInformation":false});
        let (_write_sender, write_receiver) = mpsc::sync_channel::<Result<Response>>(1);
        let mut write_receiver = Some(write_receiver);
        let (policy_sender, policy_receiver) = mpsc::sync_channel(1);
        let mut policy_receiver = Some(policy_receiver);
        policy_sender
            .send(Ok((public.clone(), Instant::now())))
            .unwrap();
        assert!(take_result(&mut write_receiver).is_none());
        assert_eq!(
            take_result(&mut policy_receiver).unwrap().unwrap().0,
            public
        );
        assert!(!response_allowed(&old, &public));
        assert!(response_allowed(&public, &public));
        assert!(!response_allowed(&Value::Null, &Value::Null));
        let another_career = json!({"scope":"fixture:2","revision":2,"editorEnabled":false,"hiddenInformation":false});
        assert!(!response_allowed(&public, &another_career));
    }
    #[test]
    fn dirty_observation_preserves_route_even_when_resume_reports_unchanged_false() {
        let policy = json!({"scope":"career:1","revision":3,"editorEnabled":false,"hiddenInformation":false});
        for state in ["refreshRequired", "unavailable"] {
            let resume = json!({"connectionReady":true,"unchanged":false,
                "workspacePolicy":policy,"observationStatus":{"state":state,"captureRevision":"capture:1"}});
            assert_eq!(
                resume_decision(&resume, None, &policy).unwrap(),
                ResumeDecision::RefreshRequired
            );
        }
    }
    #[test]
    fn successful_revision_authority_and_failure_visibility_fences_are_independent() {
        let earlier = Instant::now();
        let fence = earlier + Duration::from_millis(2);
        let later = fence + Duration::from_millis(2);
        let authority = json!({"hostInstance":"same","scope":"career:1","revision":3,"editorEnabled":false,"hiddenInformation":false});
        let newer = json!({"hostInstance":"same","scope":"career:1","revision":4,"editorEnabled":false,"hiddenInformation":false});
        assert_eq!(
            policy_observation(&authority, later, &newer, earlier),
            PolicyObservation::Accept
        );
        assert!(!visibility_can_publish(earlier, Some(fence)));
        assert!(visibility_can_publish(later, Some(fence)));
        assert_eq!(
            policy_observation(&newer, later, &authority, later),
            PolicyObservation::Stale
        );
    }
    #[test]
    fn long_unicode_paragraphs_preserve_the_entire_response_in_bounded_labels() {
        let text = "İlk on bir önerisi: Çağdaş, Şahin ve 𐐷.\n".repeat(500);
        let chunks = text_chunks(&text);
        assert!(chunks.len() > 1);
        assert!(chunks.iter().all(|chunk| chunk.len() <= 3800));
        assert_eq!(chunks.concat(), text);
        assert_eq!(text_chunks(""), [""]);
        for event in 100..125 {
            assert!(callback(event).is_ok());
        }
        assert!(callback(125).is_err());
    }
    fn page(ids: &[u32], offset: usize, total: usize, revision: &str) -> Value {
        json!({"club":"Test fixture club","source":"live","capturedAt":"2026-11-07T19:00:00Z","rosterRevision":revision,"playerCount":total,
            "page":{"offset":offset,"total":total,"players":ids.iter().map(|id|json!({"id":id,"name":format!("Fixture player {id}"),"positions":["MC"]})).collect::<Vec<_>>()}})
    }
    #[test]
    fn a_failed_capture_never_falls_back_to_a_stored_roster() {
        let mut calls = Vec::new();
        let result = load_roster(|method, _| {
            calls.push(method);
            Err("No loaded career".into())
        });
        assert!(result.is_err());
        assert_eq!(calls, ["captureRoster"]);
    }
    #[test]
    fn complete_roster_pages_require_one_revision_and_unique_players() {
        let mut calls = 0;
        let result = load_roster(|method, params| {
            calls += 1;
            Ok(match method {
                "captureRoster" => page(&[], 0, 30, "fixture:1"),
                "rosterPage" if params["offset"].is_null() => {
                    assert_eq!(params["capturedAt"], "2026-11-07T19:00:00Z");
                    page(&(1..=25).collect::<Vec<_>>(), 0, 30, "fixture:1")
                }
                _ => {
                    assert_eq!(params["offset"], 25);
                    assert_eq!(params["rosterRevision"], "fixture:1");
                    page(&[26, 27, 28, 29, 30], 25, 30, "fixture:1")
                }
            })
        })
        .unwrap();
        assert_eq!(calls, 3);
        assert_eq!(result.players.len(), 30);
        for (second_ids, revision) in [
            ([25, 27, 28, 29, 30], "fixture:1"),
            ([26, 27, 28, 29, 30], "fixture:2"),
        ] {
            assert!(
                load_roster(|method, params| Ok(if method == "captureRoster" {
                    page(&[], 0, 30, "fixture:1")
                } else if params["offset"].is_null() {
                    page(&(1..=25).collect::<Vec<_>>(), 0, 30, "fixture:1")
                } else {
                    page(&second_ids, 25, 30, revision)
                }))
                .is_err()
            );
        }
    }
    #[test]
    fn unknown_values_stay_unknown_and_non_live_pages_are_rejected() {
        assert_eq!(
            player_columns(&json!({"name":"Fixture","positions":["MC"]}))[2..],
            ["—", "—", "—", "—"]
        );
        for source in ["demo", "manual"] {
            assert!(load_roster(|method, _| {
                if method == "captureRoster" {
                    return Ok(page(&[], 0, 1, "fixture:1"));
                }
                let mut value = page(&[1], 0, 1, "fixture:1");
                value["source"] = json!(source);
                Ok(value)
            })
            .is_err());
        }
    }
    #[test]
    fn every_load_selects_the_club_from_its_fresh_capture() {
        // Synthetic clubs exercise a manager/career switch through the same
        // page flow. They are not evidence of a real multi-manager game test.
        for (club, id, timestamp) in [
            ("Fixture club A", 41, "2026-11-07T19:00:00Z"),
            ("Fixture club B", 82, "2026-11-07T19:01:00Z"),
        ] {
            let mut captured = page(&[id], 0, 1, "fixture:1");
            captured["club"] = json!(club);
            captured["capturedAt"] = json!(timestamp);
            let mut methods = Vec::new();
            let roster = load_roster(|method, params| {
                methods.push(method);
                if method == "captureRoster" {
                    // No club name/ID is supplied by the UI. The game adapter
                    // resolves the active manager and current club itself.
                    assert!(params.is_null());
                } else {
                    assert_eq!(params["capturedAt"], timestamp);
                }
                Ok(captured.clone())
            })
            .unwrap();
            assert_eq!(methods, ["captureRoster", "rosterPage"]);
            assert_eq!(roster.summary["club"], club);
            assert_eq!(roster.players[0]["id"], id);
        }
    }
    #[test]
    fn the_first_page_cannot_substitute_another_capture_or_club() {
        let captured = page(&[41], 0, 1, "fixture:1");
        for (field, replacement) in [
            ("club", json!("Another fixture club")),
            ("capturedAt", json!("2026-11-07T19:01:00Z")),
            ("gameDate", json!("2026-06-30")),
        ] {
            assert!(load_roster(|method, _| {
                let mut value = captured.clone();
                if method == "rosterPage" {
                    value[field] = replacement.clone();
                }
                Ok(value)
            })
            .is_err());
        }
        // A host with no verified current club fails before fetching players.
        for invalid in [Value::Null, json!({"source":"manual"}), {
            let mut empty = captured.clone();
            empty["playerCount"] = json!(0);
            empty
        }] {
            let mut methods = Vec::new();
            assert!(load_roster(|method, _| {
                methods.push(method);
                Ok(invalid.clone())
            })
            .is_err());
            assert_eq!(methods, ["captureRoster"]);
        }
    }
}

#[cfg(test)]
mod normal_tactic_ui_tests {
    use super::*;
    const GROUP_ARITIES: &[(i64, usize)] = &[
        (1, 5),
        (4, 5),
        (5, 3),
        (6, 2),
        (7, 3),
        (18, 3),
        (19, 3),
        (20, 3),
        (21, 5),
        (24, 3),
        (26, 4),
        (27, 3),
        (29, 3),
        (32, 2),
    ];
    #[test]
    fn fourteen_finite_public_instruction_groups_match_actual_schema_without_phase_defaults() {
        let schema: Value =
            serde_json::from_str(include_str!("native_tactic_options.json")).unwrap();
        assert_eq!(NORMAL_TACTIC_CHOICES.len(), 47);
        assert_eq!(GROUP_ARITIES.len(), 14);
        for &(instruction, arity) in GROUP_ARITIES {
            let selector = schema["selectors"]
                .as_array()
                .unwrap()
                .iter()
                .find(|row| row["instructionId"] == instruction)
                .unwrap();
            let options = selector["options"].as_array().unwrap();
            assert_eq!(options.len(), arity);
            for option in options {
                let id = option["optionId"].as_u64().unwrap();
                let key = option["key"].as_str().unwrap();
                assert!(NORMAL_TACTIC_CHOICES.contains(&(instruction, id, key)));
                // This synthetic catalogue phase remains distinct from the
                // possession Boolean and from the other instruction's phase.
                let phase_id = match instruction {
                    1 => 7,
                    4 => 9,
                    5 => 5,
                    7 => 6,
                    20 => 2,
                    24 => 10,
                    6 => 3,
                    18 => 8,
                    19 => 11,
                    26 => 0,
                    27 => 1,
                    29 => 12,
                    32 => 6,
                    _ => 4,
                };
                let instruction_key =
                    json!({"phase":"inPossession","instructionId":instruction,"phaseId":phase_id});
                let choice = json!({"instruction":instruction_key,"optionId":id,"optionKey":key});
                assert!(normal_tactic_choice_supported(&choice));
                let before = options
                    .iter()
                    .find(|before| before["optionId"] != id)
                    .unwrap();
                let before = json!({"instruction":instruction_key,"optionId":before["optionId"],"optionKey":before["key"]});
                let (mut value, mut draft, policy) = preview();
                draft["changes"] = json!([choice.clone()]);
                value["proposal"]["changes"] = draft["changes"].clone();
                value["changes"][0]["instruction"] = instruction_key;
                value["changes"][0]["before"] = before;
                value["changes"][0]["after"] = draft["changes"][0].clone();
                validate_normal_tactic_preview(&value, "capture:1", &draft, &policy).unwrap();
                assert_eq!(
                    value["proposal"]["changes"][0]["instruction"]["phaseId"],
                    phase_id
                );
                let core =
                    fm27_core::normal_instructions::NormalInstruction::from_option_id(id as u32)
                        .unwrap();
                assert_eq!(i64::from(core.instruction_id()), instruction);
                assert!(core
                    .options()
                    .iter()
                    .any(
                        |(actual_id, actual_key)| u64::from(*actual_id) == id && *actual_key == key
                    ));
                for other in GROUP_ARITIES
                    .iter()
                    .map(|(id, _)| *id)
                    .filter(|other| *other != instruction)
                {
                    let mut crossed = choice.clone();
                    crossed["instruction"]["instructionId"] = json!(other);
                    assert!(!normal_tactic_choice_supported(&crossed));
                }
                let mut wrong_phase = choice;
                wrong_phase["instruction"]["phase"] = json!("outOfPossession");
                assert!(!normal_tactic_choice_supported(&wrong_phase));
            }
        }
    }
    #[test]
    fn normal_instruction_preview_never_truncates_or_promotes_cross_group_options() {
        let (mut value, mut draft, policy) = preview();
        let original = draft.clone();
        let passing = json!({"instruction":{"phase":"inPossession","instructionId":1,"phaseId":7},"optionId":2_019_653_698u32,"optionKey":"PassingStyleMoreDirect"});
        draft["changes"]
            .as_array_mut()
            .unwrap()
            .push(passing.clone());
        let two_changes = draft.clone();
        assert!(!normal_tactic_draft_supported(&draft));
        assert_eq!(draft, two_changes);
        assert_eq!(draft["changes"].as_array().unwrap().len(), 2);
        assert!(validate_normal_tactic_preview(&value, "capture:1", &draft, &policy).is_err());
        draft = original;
        value["changes"][0]["before"] = passing;
        assert!(validate_normal_tactic_preview(&value, "capture:1", &draft, &policy).is_err());
        for (id, key) in [
            (0, "TempoNone"),
            (1_496_610_426, "PassingDirectnessNone"),
            (1_483_944_022, "TempoNone"),
            (1_951_095_402, "TempoNone"),
        ] {
            let mut wrong = draft["changes"][0].clone();
            wrong["optionId"] = json!(id);
            wrong["optionKey"] = json!(key);
            assert!(!normal_tactic_choice_supported(&wrong));
        }
    }
    #[test]
    fn width_uses_fresh_proposal_phase_and_preserves_all_normal_admission_boundaries() {
        let (mut value, mut draft, policy) = preview();
        let instruction = json!({"phase":"inPossession","instructionId":4,"phaseId":9});
        let before = json!({"instruction":instruction,"optionId":1_951_095_402u32,"optionKey":"TeamWidthNone"});
        let after = json!({"instruction":instruction,"optionId":1_244_744_824u32,"optionKey":"SetupWiderInPossession"});
        draft["changes"] = json!([after.clone()]);
        value["proposal"]["changes"] = draft["changes"].clone();
        value["changes"][0]["instruction"] = instruction;
        value["changes"][0]["before"] = before;
        value["changes"][0]["after"] = after;
        value["changes"][0]["instructionLabel"] = json!("Observed fixture width label");
        value["changes"][0]["optionLabel"] = json!("Observed fixture wider label");
        assert!(normal_tactic_draft_supported(&draft));
        validate_normal_tactic_preview(&value, "capture:1", &draft, &policy).unwrap();
        assert_eq!(value["proposal"]["changes"][0]["instruction"]["phaseId"], 9);
        for (key, replacement) in [
            ("supportedSubset", json!("anyHistory")),
            ("targetScope", json!("activeMatch")),
            ("undoScope", json!("arbitraryRestore")),
        ] {
            let mut forged = value.clone();
            forged[key] = replacement;
            assert!(validate_normal_tactic_preview(&forged, "capture:1", &draft, &policy).is_err());
        }
        let mut phase = value.clone();
        phase["changes"][0]["before"]["instruction"]["phaseId"] = json!(4);
        assert!(validate_normal_tactic_preview(&phase, "capture:1", &draft, &policy).is_err());
        let mut multi = draft.clone();
        multi["changes"]
            .as_array_mut()
            .unwrap()
            .push(proposal()["changes"][0].clone());
        assert!(!normal_tactic_draft_supported(&multi));
        let mut blocked = value;
        blocked["writeEnabled"] = json!(false);
        blocked["blockers"] = json!(["selectableNow"]);
        validate_normal_tactic_preview(&blocked, "capture:1", &draft, &policy).unwrap();
        assert_ne!(blocked["writeEnabled"], true);
    }
    #[test]
    fn variable_arity_families_keep_actual_choice_identity_and_phase_without_default_assumptions() {
        for &(instruction_id, arity) in GROUP_ARITIES.iter().filter(|(_, arity)| *arity != 5) {
            let options: Vec<_> = NORMAL_TACTIC_CHOICES
                .iter()
                .filter(|(id, _, _)| *id == instruction_id)
                .collect();
            assert_eq!(options.len(), arity);
            let phase_id = match instruction_id {
                5 => 8,
                7 => 10,
                20 => 2,
                24 => 11,
                6 => 3,
                18 => 5,
                19 => 6,
                26 => 7,
                27 => 9,
                29 => 12,
                32 => 0,
                _ => unreachable!(),
            };
            let instruction =
                json!({"phase":"inPossession","instructionId":instruction_id,"phaseId":phase_id});
            for before in &options {
                for after in &options {
                    let selected =
                        json!({"instruction":instruction,"optionId":after.1,"optionKey":after.2});
                    assert!(normal_tactic_choice_supported(&selected));
                    if before.1 == after.1 {
                        continue;
                    }
                    let (mut value, mut draft, policy) = preview();
                    draft["changes"] = json!([selected.clone()]);
                    value["proposal"]["changes"] = draft["changes"].clone();
                    value["changes"][0]["instruction"] = instruction.clone();
                    value["changes"][0]["before"] =
                        json!({"instruction":instruction,"optionId":before.1,"optionKey":before.2});
                    value["changes"][0]["after"] = selected.clone();
                    validate_normal_tactic_preview(&value, "capture:1", &draft, &policy).unwrap();
                    assert_eq!(value["changes"][0]["instruction"]["phaseId"], phase_id);
                    let mut phase = value.clone();
                    phase["changes"][0]["before"]["instruction"]["phaseId"] = json!(4);
                    assert!(
                        validate_normal_tactic_preview(&phase, "capture:1", &draft, &policy)
                            .is_err()
                    );
                    let mut multi = draft.clone();
                    multi["changes"]
                        .as_array_mut()
                        .unwrap()
                        .push(proposal()["changes"][0].clone());
                    assert!(!normal_tactic_draft_supported(&multi));
                    let mut history = value.clone();
                    history["supportedSubset"] = json!("anyHistory");
                    assert!(
                        validate_normal_tactic_preview(&history, "capture:1", &draft, &policy)
                            .is_err()
                    );
                    let mut disabled = value;
                    disabled["writeEnabled"] = json!(false);
                    disabled["blockers"] = json!(["selectableNow"]);
                    validate_normal_tactic_preview(&disabled, "capture:1", &draft, &policy)
                        .unwrap();
                    assert_eq!(disabled["writeEnabled"], false);
                }
            }
        }
        // Exact public keys include the real ordinal-zero TimeWasting choice;
        // the UI has no middle/default ordinal metadata or guessed None alias.
        for (instruction, id, key) in [
            (5, 1_934_574_368u64, "CreativeFreedomNone"),
            (7, 1_315_850_041, "WasteTimeLessOften"),
        ] {
            assert!(NORMAL_TACTIC_CHOICES.contains(&(instruction, id, key)));
            let wrong = json!({"instruction":{"phase":"inPossession","instructionId":instruction,"phaseId":9},"optionId":id,"optionKey":"TimeWastingNone"});
            assert!(!normal_tactic_choice_supported(&wrong));
        }
        // Historical UI labels are not aliases for either new family. The
        // actual loaded association supplies the labels, phase and ordering.
        for (instruction, id, alias) in [
            (20, 1_987_666_283u64, "PassIntoSpace"),
            (24, 1_365_857_100u64, "PlayOutOfDefence"),
            (20, 1_196_126_273u64, "BuildUpStrategyNone"),
            (24, 1_732_331_848u64, "PassReceptionNone"),
        ] {
            let choice = json!({"instruction":{"phase":"inPossession","instructionId":instruction,"phaseId":10},"optionId":id,"optionKey":alias});
            assert!(!normal_tactic_choice_supported(&choice));
        }
    }
    #[test]
    fn actual_catalogue_group_gate_preserves_variable_order_phase_and_unknown_draft_only() {
        for &(id, arity) in GROUP_ARITIES {
            let options: Vec<_> = NORMAL_TACTIC_CHOICES
                .iter()
                .filter(|(group, _, _)| *group == id)
                .collect();
            assert_eq!(options.len(), arity);
            let phase = (id as u64 + 3) % 13;
            let choice = json!({"instruction":{"phase":"inPossession","instructionId":id,"phaseId":phase},"optionId":options[0].1,"optionKey":options[0].2});
            // A reverse loaded order is deliberately distinct from the
            // finite registry's native order; the UI never sorts or rewrites it.
            let loaded:Vec<_>=options.iter().rev().enumerate().map(|(index,row)|json!({"nativeValue":row.1,"key":row.2,"label":format!("Actual fixture {index}")})).collect();
            let catalog = json!({"state":"observed","observed":{"associations":[{"instruction":{"nativeValue":id,"key":normal_tactic_group_key(id).unwrap()},"phase":{"nativeValue":phase},"currentSelectable":null,"options":loaded}]}});
            let original = catalog.clone();
            assert!(normal_tactic_loaded_choice_supported(&catalog, &choice));
            assert_eq!(catalog, original);
            let draft = json!({"changes":[choice.clone()],"explanation":"Actual fixture choice"});
            assert!(normal_tactic_loaded_draft_supported(&catalog, &draft));
            assert!(catalog["observed"]["associations"][0]["currentSelectable"].is_null());
            let (mut preview, mut expected, policy) = preview();
            expected["changes"] = draft["changes"].clone();
            preview["proposal"]["changes"] = draft["changes"].clone();
            preview["changes"][0]["instruction"] = choice["instruction"].clone();
            preview["changes"][0]["before"] = json!({"instruction":choice["instruction"],"optionId":options[1].1,"optionKey":options[1].2});
            preview["changes"][0]["after"] = choice.clone();
            preview["writeEnabled"] = json!(false);
            preview["blockers"] = json!(["selectableNow"]);
            validate_normal_tactic_preview(&preview, "capture:1", &expected, &policy).unwrap();
            assert_eq!(preview["writeEnabled"], false);
            for mutation in 0..8 {
                let mut changed = catalog.clone();
                match mutation {
                    0 => {
                        changed["observed"]["associations"][0]["options"]
                            .as_array_mut()
                            .unwrap()
                            .pop();
                    }
                    1 => changed["observed"]["associations"][0]["options"][0] = loaded[1].clone(),
                    2 => {
                        changed["observed"]["associations"][0]["options"][0]["key"] =
                            json!("InventedAlias")
                    }
                    3 => {
                        changed["observed"]["associations"][0]["phase"]["nativeValue"] =
                            json!((phase + 1) % 13)
                    }
                    4 => changed["observed"]["associations"][0]["currentSelectable"] = json!(false),
                    5 => {
                        changed["observed"]["associations"][0]["instruction"]["key"] =
                            json!("AnotherGroup")
                    }
                    6 => {
                        let duplicate = changed["observed"]["associations"][0].clone();
                        changed["observed"]["associations"]
                            .as_array_mut()
                            .unwrap()
                            .push(duplicate);
                    }
                    _ => {
                        changed["observed"]["associations"][0]["currentSelectable"] = json!("true")
                    }
                }
                assert!(!normal_tactic_loaded_choice_supported(&changed, &choice));
            }
        }
    }
    fn proposal() -> Value {
        let value = json!({"context":{"careerId":null,"sessionId":"a".repeat(32),"nativeContextId":"b".repeat(64),"captureRevision":"capture:1","clubId":1,"teamId":2,"tacticId":"c".repeat(64),"slot":0},"changes":[{"instruction":{"phase":"inPossession","instructionId":21,"phaseId":4},"optionId":543778113,"optionKey":"MuchHigherTempo"}],"explanation":"Tempoyu yükselt."});
        let typed: fm27_core::tactics::TacticProposal = serde_json::from_value(value).unwrap();
        typed.validate().unwrap();
        serde_json::to_value(typed).unwrap()
    }
    fn preview() -> (Value, Value, Value) {
        let proposal = proposal();
        let choice = proposal["changes"][0].clone();
        let mut before = choice.clone();
        before["optionKey"] = json!("TempoNone");
        before["optionId"] = json!(1_496_610_426u32);
        let typed = fm27_core::tactics::TacticPreview {
            proposal: serde_json::from_value(proposal.clone()).unwrap(),
            changes: vec![fm27_core::tactics::TacticPreviewChange {
                instruction: serde_json::from_value(choice["instruction"].clone()).unwrap(),
                before: serde_json::from_value(before).unwrap(),
                after: serde_json::from_value(choice).unwrap(),
                instruction_label: "Tempo".into(),
                option_label: "Much Higher Tempo".into(),
            }],
            normal_game_action: true,
            write_enabled: true,
            blockers: vec![],
            policy_revision: 7,
        };
        let mut value = serde_json::to_value(typed).unwrap();
        value["guard"] = json!("d".repeat(64));
        value["targetScope"] = json!("currentStoredTeamSlot");
        value["supportedSubset"] = json!("noApplicableSetPieceHistory");
        value["undoScope"] = json!("authoredTacticSettingsOnly");
        value["workflowNote"] = json!("Olağan bildirimler geri sarılmaz.");
        (
            value,
            json!({"changes":proposal["changes"],"explanation":proposal["explanation"]}),
            json!({"revision":7}),
        )
    }
    fn pending() -> PendingTactic {
        PendingTactic {
            id: "e".repeat(32),
            direction: "apply".into(),
            undo_of: None,
            scope: "workspace:old".into(),
            host: "host:1".into(),
        }
    }
    fn outcome(state: &str) -> Value {
        let pending = pending();
        if matches!(state, "absent" | "retired") {
            return json!({"operationId":pending.id,"state":state,"sealed":true});
        }
        json!({"operationId":pending.id,"state":state,"sealed":true,"entry":{"operationId":pending.id,"proposal":proposal(),"direction":"apply","undoOf":null,"state":state,"undo":null},"observation":{"state":"refreshRequired","captureRevision":"capture:2","operationId":pending.id}})
    }
    #[test]
    fn actual_core_preview_requires_full_server_plan_and_current_policy_without_partial_truncation()
    {
        let (value, draft, policy) = preview();
        validate_normal_tactic_preview(&value, "capture:1", &draft, &policy).unwrap();
        for field in ["guard", "targetScope", "supportedSubset", "undoScope"] {
            let mut bad = value.clone();
            bad[field] = json!("unverified");
            assert!(validate_normal_tactic_preview(&bad, "capture:1", &draft, &policy).is_err());
        }
        assert!(validate_normal_tactic_preview(&value, "capture:2", &draft, &policy).is_err());
        assert!(validate_normal_tactic_preview(
            &value,
            "capture:1",
            &draft,
            &json!({"revision":8})
        )
        .is_err());
        let mut changed = draft.clone();
        changed["changes"]
            .as_array_mut()
            .unwrap()
            .push(draft["changes"][0].clone());
        assert!(validate_normal_tactic_preview(&value, "capture:1", &changed, &policy).is_err());
        let mut bad = value.clone();
        bad["blockers"] = json!(["Yazma bağlantısı kapalı."]);
        assert!(validate_normal_tactic_preview(&bad, "capture:1", &draft, &policy).is_err());
    }
    #[test]
    fn sealed_status_binds_original_id_host_and_direction_even_after_revision_or_scope_change() {
        let pending = pending();
        let rotated = validate_normal_tactic_bound_outcome(
            &outcome("confirmed"),
            &pending,
            "host:2",
            Some("host:2"),
        )
        .unwrap_err();
        for guidance in [
            "önceki oyun bağlantısına",
            "eski komut yeniden gönderilmedi",
            "FM27’yi tamamen kapatıp yeniden aç",
            "farklı bir kariyer yükle",
            "Belirsiz işlem kaydı korunur",
        ] {
            assert!(rotated.contains(guidance));
        }
        for state in [
            "pending",
            "indeterminate",
            "confirmed",
            "rejected",
            "absent",
            "retired",
        ] {
            let value = outcome(state);
            validate_normal_tactic_bound_outcome(&value, &pending, "host:1", Some("host:1"))
                .unwrap();
            assert!(validate_normal_tactic_bound_outcome(
                &value,
                &pending,
                "host:2",
                Some("host:2")
            )
            .is_err());
            assert!(validate_normal_tactic_bound_outcome(
                &value,
                &pending,
                "host:1",
                Some("host:2")
            )
            .is_err());
            let mut bad = value.clone();
            bad["sealed"] = json!(false);
            assert!(validate_normal_tactic_outcome(&bad, &pending).is_err());
            let mut bad = value;
            bad["operationId"] = json!("f".repeat(32));
            assert!(validate_normal_tactic_outcome(&bad, &pending).is_err());
        }
        let mut bad = outcome("confirmed");
        bad["entry"]["direction"] = json!("undo");
        bad["entry"]["undoOf"] = json!("f".repeat(32));
        assert!(validate_normal_tactic_outcome(&bad, &pending).is_err());
        assert!(workspace_event_allowed(false, Screen::Tactics, 1602));
        assert!(!workspace_event_allowed(false, Screen::Tactics, 1601));
    }
    #[test]
    fn explicit_undo_token_uses_new_revision_without_rewriting_original_proposal_context() {
        let mut entry = outcome("confirmed")["entry"].clone();
        entry["undo"] = json!({"operationId":"e".repeat(32),"captureRevision":"capture:2"});
        validate_normal_tactic_entry(&entry).unwrap();
        assert_eq!(entry["proposal"]["context"]["captureRevision"], "capture:1");
        assert_eq!(
            TacticUndo::from_entry(&entry, "capture:2")
                .unwrap()
                .revision,
            "capture:2"
        );
        assert!(TacticUndo::from_entry(&entry, "capture:1").is_none());
        entry["direction"] = json!("undo");
        assert!(TacticUndo::from_entry(&entry, "capture:2").is_none());
    }
    #[test]
    fn confirmed_write_refresh_is_distinct_from_refresh_required_and_no_seal_is_inferred() {
        let pending = pending();
        let mut value = outcome("confirmed");
        value["refresh"] = json!({"state":"refreshed","sameWorkspace":true,"capturedAt":"2026-11-08T10:00:00Z","rosterRevision":"capture:2","message":"Yeni gözlem hazır."});
        validate_normal_tactic_outcome(&value, &pending).unwrap();
        value["refresh"] = json!({"state":"required","sameWorkspace":false,"capturedAt":null,"rosterRevision":null,"message":"Görünüm yeniden okunmalı."});
        validate_normal_tactic_outcome(&value, &pending).unwrap();
        value["refresh"]["rosterRevision"] = json!("capture:old");
        assert!(validate_normal_tactic_outcome(&value, &pending).is_err());
        assert!(validate_normal_tactic_outcome(
            &json!({"state":"absent","operationId":pending.id}),
            &pending
        )
        .is_err());
    }
}

#[cfg(test)]
mod preferred_move_ui_tests {
    use super::*;
    #[test]
    fn finite_ui_descriptors_match_core_and_private_native_source_without_native_authority() {
        assert_eq!(PREFERRED_MOVES_UI.len(), 61);
        assert_eq!(State::template_fields().len(), 160);
        let registry: Value =
            serde_json::from_str(include_str!("preferred_moves_registry.json")).unwrap();
        for (index, entry) in PREFERRED_MOVES_UI.iter().enumerate() {
            let core = fm27_core::preferred_moves::FIELDS
                .iter()
                .find(|field| serde_json::to_value(field.field).unwrap() == entry.key)
                .unwrap();
            assert_eq!(core.label, entry.label);
            assert_eq!(core.requires_hidden_information, entry.hidden);
            assert_eq!(registry["moves"][index]["publicField"], entry.key);
            assert_eq!(registry["moves"][index]["label"], entry.label);
            assert_eq!(registry["moves"][index]["ordinaryKind"] == 8, entry.hidden);
            assert_eq!(private_edit(entry.key), entry.hidden);
            assert_eq!(State::template_unit(entry.key).unwrap(), "boolean");
            assert_eq!(State::template_fields()[99 + index], entry.key);
            assert_eq!(ui_field_label(entry.key), entry.label);
            assert!(!entry.key.starts_with("PM"));
            assert!(callback(1700 + index).is_ok());
            assert!(callback(1800 + index).is_ok());
        }
        assert_eq!(
            PREFERRED_MOVES_UI
                .iter()
                .filter(|entry| entry.hidden)
                .count(),
            2
        );
        for key in [
            "PMrl",
            "Pprm",
            "traitUnknown",
            "../traitRunsWithBallDownLeft",
        ] {
            assert!(preferred_move_ui(key).is_none());
            assert!(State::template_unit(key).is_err());
        }
        assert!(callback(1761).is_err());
        assert!(callback(1861).is_err());
    }
    #[test]
    fn trait_missing_and_false_remain_distinct_through_projection_draft_and_fresh_inspection() {
        let key = PREFERRED_MOVES_UI[0].key;
        assert_eq!(preferred_move_observed(&json!({}), key), None);
        assert_eq!(
            preferred_move_observed(&json!({key:false}), key),
            Some(false)
        );
        assert_eq!(preferred_move_observed(&json!({key:true}), key), Some(true));
        assert_eq!(preferred_move_observed(&json!({key:0}), key), None);
        assert_eq!(preferred_move_state(None), "Bilinmiyor");
        assert_eq!(display_edit_scalar("boolean", &json!(false)), "Kapalı");
        assert_eq!(parse_edit_input("boolean", "false").unwrap(), json!(false));
        assert!(parse_edit_input("boolean", "0").is_err());
        let item = json!({"playerId":42,"playerName":"Fixture","field":key,"before":{"unit":"boolean","value":true},"after":{"unit":"boolean","value":false}});
        let inspection = json!({"playerId":42,"playerName":"Fixture","field":key,"canEdit":true,"unit":"boolean","value":true,"message":"Fixture","context":{"careerId":null,"sessionId":"a".repeat(32),"nativeContextId":"b".repeat(64),"captureRevision":"fixture:1","playerUid":42}});
        let request = prepared_template_request(&item, &inspection, &[])
            .unwrap()
            .unwrap();
        assert_eq!(
            request["requestedAfter"],
            json!({"unit":"boolean","value":false})
        );
        assert_eq!(request["context"], inspection["context"]);
        let mut changed = inspection;
        changed["value"] = json!(false);
        assert!(prepared_template_request(&item, &changed, &[]).is_err());
    }
}

#[cfg(test)]
mod preferred_move_filter_ui_tests {
    use super::*;
    #[test]
    fn closed_three_state_callbacks_keep_false_as_core_query_intent_without_unknown_defaults() {
        for (index, entry) in PREFERRED_MOVES_UI.iter().enumerate() {
            let mut query = json!({"search":"Fixture"});
            for expected in [Some(true), Some(false), None] {
                set_trait_filter(&mut query, index, expected, true).unwrap();
                let typed: fm27_core::scouting::PlayerQuery =
                    serde_json::from_value(query.clone()).unwrap();
                typed.validate().unwrap();
                assert_eq!(typed.preferred_moves.get(entry.key).copied(), expected);
                assert_eq!(
                    typed.requires_hidden_information(),
                    expected.is_some() && entry.hidden
                );
                assert_eq!(query["search"], "Fixture");
            }
            for mode in 0..3 {
                assert!(callback(2000 + index * 3 + mode).is_ok());
            }
        }
        for event in 1900..=1903 {
            assert!(callback(event).is_ok());
        }
        assert!(callback(2183).is_err());
        let mut query = json!({});
        set_trait_filter(&mut query, 0, Some(false), false).unwrap();
        assert_eq!(query["preferredMoves"][PREFERRED_MOVES_UI[0].key], false);
        set_trait_filter(&mut query, 0, None, false).unwrap();
        assert!(query.get("preferredMoves").is_none());
    }
    #[test]
    fn cap16_rejects_only_new_rules_atomically_and_keeps_replacement_and_removal_available() {
        let mut query = json!({"minAge":18});
        for index in 0..16 {
            set_trait_filter(&mut query, index, Some(false), false).unwrap();
        }
        let full = query.clone();
        assert!(set_trait_filter(&mut query, 16, Some(true), false).is_err());
        assert_eq!(query, full);
        set_trait_filter(&mut query, 3, Some(true), false).unwrap();
        assert_eq!(query["preferredMoves"][PREFERRED_MOVES_UI[3].key], true);
        set_trait_filter(&mut query, 0, None, false).unwrap();
        set_trait_filter(&mut query, 16, Some(false), false).unwrap();
        assert_eq!(query["preferredMoves"].as_object().unwrap().len(), 16);
        assert_eq!(query["minAge"], 18);
        let malformed = json!({"preferredMoves":{PREFERRED_MOVES_UI[0].key:null}});
        let mut current = malformed.clone();
        assert!(set_trait_filter(&mut current, 0, Some(false), false).is_err());
        assert_eq!(current, malformed);
    }
    #[test]
    fn disclosure_revocation_removes_private_conditions_and_saved_projection_but_keeps_public_false(
    ) {
        let public = PREFERRED_MOVES_UI
            .iter()
            .position(|entry| !entry.hidden)
            .unwrap();
        let hidden: Vec<_> = PREFERRED_MOVES_UI
            .iter()
            .enumerate()
            .filter_map(|(index, entry)| entry.hidden.then_some(index))
            .collect();
        let mut query = json!({});
        set_trait_filter(&mut query, public, Some(false), true).unwrap();
        for index in &hidden {
            set_trait_filter(&mut query, *index, Some(false), true).unwrap();
        }
        let mut denied = query.clone();
        assert!(set_trait_filter(&mut denied, public, Some(true), false).is_err());
        assert_eq!(denied, query);
        let mut local = LocalWorkspace {
            query,
            trait_filter_page: 56,
            fields: HashMap::from([("filterName".into(), "Private fixture".into())]),
            saved_running: Some("old".into()),
            filter_selected: Some("old".into()),
            ..Default::default()
        };
        local.revoke_private();
        local.revoke_saved_filter_projection();
        assert_eq!(local.query["preferredMoves"].as_object().unwrap().len(), 1);
        assert_eq!(
            local.query["preferredMoves"][PREFERRED_MOVES_UI[public].key],
            false
        );
        assert_eq!(local.trait_filter_page, 0);
        assert!(local.saved_running.is_none());
        assert!(local.filter_selected.is_none());
        assert!(!local.fields.contains_key("filterName"));
        for index in hidden {
            assert!(local.query["preferredMoves"]
                .get(PREFERRED_MOVES_UI[index].key)
                .is_none());
            assert!(set_trait_filter(&mut local.query, index, Some(false), false).is_err());
        }
    }
    #[test]
    fn text_anchor_uses_text_rendering_module_and_hosts_skips_menu_body_content() {
        assert_eq!(
            enum_image_for("TextAnchor"),
            "UnityEngine.TextRenderingModule.dll"
        );
        assert_eq!(
            enum_image_for("DisplayStyle"),
            "UnityEngine.UIElementsModule.dll"
        );
        assert!(!should_descend_host_element(true, "MenuBody", false));
        assert!(should_descend_host_element(
            true,
            "MainNavigationBar",
            false
        ));
        assert!(should_descend_host_element(
            true,
            "ManagingClubButtons",
            true
        ));
    }
}
