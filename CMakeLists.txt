cmake_minimum_required(VERSION 3.24)
project(Musea VERSION 0.1.12 LANGUAGES CXX)
set(CMAKE_CXX_STANDARD 17)
set(CMAKE_CXX_STANDARD_REQUIRED ON)
if(CMAKE_SYSTEM_NAME STREQUAL "Linux")
    # Qt compiles BIG_RESOURCES in a separate object library that also needs PIC.
    set(CMAKE_POSITION_INDEPENDENT_CODE ON)
    # Distribution plugins may have no RPATH entry for CMake to rewrite.
    if(NOT DEFINED QT_DEPLOY_USE_PATCHELF)
        set(QT_DEPLOY_USE_PATCHELF ON)
    endif()
    set(musea_deploy_options INCLUDE_PLUGINS qxcb qwayland)
endif()
find_package(Qt6 6.12 REQUIRED COMPONENTS Quick QuickControls2 Multimedia Concurrent Network)
qt_standard_project_setup(REQUIRES 6.12)
include(FetchContent)
FetchContent_Declare(Corrosion GIT_REPOSITORY https://github.com/corrosion-rs/corrosion.git GIT_TAG v0.5.2 GIT_SHALLOW TRUE)
FetchContent_MakeAvailable(Corrosion)
corrosion_import_crate(MANIFEST_PATH "${CMAKE_CURRENT_SOURCE_DIR}/Cargo.toml" CRATES musea_core LOCKED)
corrosion_add_cxxbridge(musea_bridge CRATE musea_core FILES lib.rs)
qt_add_executable(Musea WIN32 MACOSX_BUNDLE desktop/main.cpp desktop/video_preview.cpp desktop/video_preview.h
    desktop/startup_cache.cpp desktop/startup_cache.h desktop/update_checker.cpp desktop/update_checker.h
    desktop/listening_letters.cpp desktop/listening_letters.h)
target_compile_definitions(Musea PRIVATE MUSEA_VERSION="${PROJECT_VERSION}")
file(WRITE "${CMAKE_CURRENT_BINARY_DIR}/musea-version.txt" "${PROJECT_VERSION}\n")
if(APPLE)
    enable_language(OBJCXX)
    find_library(APPKIT_FRAMEWORK AppKit REQUIRED)
    find_library(SECURITY_FRAMEWORK Security REQUIRED)
    find_library(SYSTEM_CONFIGURATION_FRAMEWORK SystemConfiguration REQUIRED)
    set_source_files_properties(desktop/fonts/OFL-Source-Han-Sans.txt PROPERTIES MACOSX_PACKAGE_LOCATION Resources)
    target_sources(Musea PRIVATE desktop/window_mac.mm desktop/fonts/OFL-Source-Han-Sans.txt)
    set_source_files_properties(desktop/icons/musea.icns PROPERTIES MACOSX_PACKAGE_LOCATION Resources)
    target_sources(Musea PRIVATE desktop/icons/musea.icns)
    set_target_properties(Musea PROPERTIES MACOSX_BUNDLE_ICON_FILE musea.icns)
    target_link_libraries(Musea PRIVATE ${APPKIT_FRAMEWORK})
    target_link_libraries(musea_bridge PUBLIC ${SECURITY_FRAMEWORK} ${SYSTEM_CONFIGURATION_FRAMEWORK})
elseif(WIN32)
    enable_language(RC)
    target_sources(Musea PRIVATE desktop/icons/musea.rc)
    target_link_libraries(musea_bridge PUBLIC bcrypt)
    target_link_libraries(Musea PRIVATE advapi32 shell32 ole32 uuid)
    if(MSVC)
        set(CMAKE_INSTALL_SYSTEM_RUNTIME_DESTINATION bin)
        include(InstallRequiredSystemLibraries)
        list(APPEND musea_deploy_options NO_COMPILER_RUNTIME)
    endif()
elseif(CMAKE_SYSTEM_NAME STREQUAL "Linux" AND NOT DEFINED CMAKE_RUNTIME_OUTPUT_DIRECTORY)
    # Keep the executable clear of the generated QML module directory named Musea.
    set_target_properties(Musea PROPERTIES RUNTIME_OUTPUT_DIRECTORY "${CMAKE_CURRENT_BINARY_DIR}/bin")
endif()
set_source_files_properties(desktop/qml/ThemePalette.qml PROPERTIES QT_QML_SINGLETON_TYPE TRUE)
qt_add_qml_module(Musea URI Musea VERSION 1.0 QML_FILES
    desktop/qml/Main.qml
    desktop/qml/Theme.qml
    desktop/qml/ThemePalette.qml
    desktop/qml/AccountAvatar.qml
    desktop/qml/SourceBadge.qml
    desktop/qml/MusicCatalog.qml
    desktop/qml/Sidebar.qml
    desktop/qml/NavItem.qml
    desktop/qml/TopBar.qml
    desktop/qml/LiveFeed.qml
    desktop/qml/Skeleton.qml
    desktop/qml/SkeletonRows.qml
    desktop/qml/HomePage.qml
    desktop/qml/HomeExtras.qml
    desktop/qml/VideoCard.qml
    desktop/qml/SearchPage.qml
    desktop/qml/LibraryPage.qml
    desktop/qml/PlayerBar.qml
    desktop/qml/ImmersivePage.qml
    desktop/qml/CoverArtwork.qml
    desktop/qml/LineIcon.qml
    desktop/qml/HeartButton.qml
    desktop/qml/FavoritesPage.qml
    desktop/qml/QueueView.qml
    desktop/qml/PartsView.qml
    desktop/qml/SettingsDialog.qml
    desktop/qml/AccentColorDialog.qml
    desktop/qml/MuseaButton.qml
    desktop/qml/MuseaField.qml
    desktop/qml/MuseaDialog.qml
    desktop/qml/MuseaMenu.qml
    desktop/qml/MuseaMenuItem.qml
    desktop/qml/MuseaScrollBar.qml
    desktop/qml/ImportDialog.qml
    desktop/qml/BiliLoginDialog.qml
    desktop/qml/CommentsView.qml
    desktop/qml/CommentRow.qml
    desktop/qml/FloatingLyricsWindow.qml
    desktop/qml/LyricTypography.qml
)
qt_add_resources(Musea "app_icon"
    PREFIX "/musea/icons"
    BASE "desktop/icons"
    FILES desktop/icons/musea.png
)
qt_add_resources(Musea "lyric_fonts" BIG_RESOURCES
    PREFIX "/qt/qml/Musea"
    FILES
    desktop/fonts/SourceHanSansCN-VF.otf
    desktop/fonts/SourceHanSansJP-VF.otf
    OPTIONS --threshold 0
)
set_target_properties(Musea PROPERTIES MACOSX_BUNDLE_GUI_IDENTIFIER app.musea.player MACOSX_BUNDLE_BUNDLE_VERSION ${PROJECT_VERSION})
target_link_libraries(Musea PRIVATE Qt6::Quick Qt6::QuickControls2 Qt6::Multimedia Qt6::Concurrent Qt6::Network musea_bridge)
add_executable(musea_startup_cache_test EXCLUDE_FROM_ALL desktop/tests/startup_cache_test.cpp desktop/startup_cache.cpp)
target_link_libraries(musea_startup_cache_test PRIVATE Qt6::Gui Qt6::Network Qt6::Concurrent)
add_executable(musea_update_checker_test EXCLUDE_FROM_ALL desktop/tests/update_checker_test.cpp
    desktop/update_checker.cpp desktop/update_checker.h)
target_link_libraries(musea_update_checker_test PRIVATE Qt6::Gui Qt6::Network Qt6::Concurrent musea_bridge)
install(TARGETS Musea BUNDLE DESTINATION . RUNTIME DESTINATION bin)
install(FILES LICENSE desktop/fonts/OFL-Source-Han-Sans.txt third_party/licenses/netease-qq-music-api.txt DESTINATION licenses)
if(CMAKE_SYSTEM_NAME STREQUAL "Linux")
    install(FILES desktop/icons/app.musea.player.desktop DESTINATION share/applications)
    install(FILES desktop/icons/musea.png DESTINATION share/icons/hicolor/512x512/apps
        RENAME app.musea.player.png)
endif()
qt_generate_deploy_qml_app_script(TARGET Musea OUTPUT_SCRIPT deploy_script
    NO_UNSUPPORTED_PLATFORM_ERROR ${musea_deploy_options})
install(SCRIPT ${deploy_script})
