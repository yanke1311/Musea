package app.musea.player.ui.components

import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import app.musea.player.core.TrackInfo
import app.musea.player.core.Video
import app.musea.player.ui.theme.Ink
import app.musea.player.ui.theme.LocalPalette

/** 标题最多两行、作者一行。 */
@Composable
fun TitleBlock(title: String, subtitle: String, modifier: Modifier = Modifier, active: Boolean = false, titleSize: Int = 14, subtitleSize: Int = 12) {
    val palette = LocalPalette.current
    Column(modifier) {
        Text(
            title,
            style = textStyle(titleSize, 550, 1.38f, color = if (active) palette.deep else Ink.Text),
            maxLines = 2,
            overflow = TextOverflow.Ellipsis,
        )
        Text(
            subtitle,
            style = textStyle(subtitleSize, 400, color = Ink.Text.copy(alpha = 0.63f)),
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
            modifier = Modifier.padding(top = 3.dp),
        )
    }
}

/** 横向列表里的专辑卡：16:10 封面 + 标题 + UP。 */
@Composable
fun AlbumCard(video: Video, width: Dp, radius: Dp, onClick: () -> Unit, modifier: Modifier = Modifier) {
    val key = androidx.compose.runtime.remember { Any() }
    val origin = app.musea.player.ui.LocalCoverOrigin.current
    Column(modifier.width(width).plainClickable { origin.value = key; onClick() }) {
        Cover(
            video.cover,
            Modifier.fillMaxWidth().aspectRatio(1.6f),
            shape = RoundedCornerShape(radius * 0.68f), sharedKey = key,
        )
        Text(
            video.title,
            style = textStyle(13.5f, 550, 1.38f, spacing = -0.08f, color = Ink.Text),
            maxLines = 2,
            overflow = TextOverflow.Ellipsis,
            modifier = Modifier.padding(top = 6.dp),
        )
        Text(
            video.upLine,
            style = textStyle(11.5f, 400, 1.4f, color = Ink.Sub),
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
            modifier = Modifier.padding(top = 3.dp),
        )
    }
}

/** 列表行：方形封面 + 标题 + UP + 右侧附加按钮。 */
@Composable
fun VideoRow(
    cover: String,
    title: String,
    subtitle: String,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
    active: Boolean = false,
    trailing: (@Composable () -> Unit)? = null,
) {
    val key = androidx.compose.runtime.remember { Any() }
    val origin = app.musea.player.ui.LocalCoverOrigin.current
    val dense = app.musea.player.ui.LocalPrefs.current.dense
    Row(
        modifier
            .fillMaxWidth()
            .heightIn(min = if (dense) 54.dp else 64.dp)
            .plainClickable { origin.value = key; onClick() }
            .padding(vertical = 5.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Cover(cover, Modifier.size(if (dense) 41.dp else 49.dp), shape = RoundedCornerShape(11.dp), sharedKey = key)
        TitleBlock(title, subtitle, Modifier.weight(1f).padding(start = 12.dp), active = active)
        Spacer(Modifier.width(4.dp))
        trailing?.invoke()
    }
}

@Composable
fun MoreButton(color: Color = Ink.RowAction, onClick: () -> Unit) {
    GlyphBtn(app.musea.player.ui.theme.MuseaIcons.More, color, iconSize = 19.dp, width = 36.dp, onClick = onClick)
}

/** 队列/收藏里的曲目行。 */
@Composable
fun TrackRow(
    track: TrackInfo,
    active: Boolean,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
    trailing: (@Composable () -> Unit)? = null,
) {
    VideoRow(
        cover = track.cover,
        title = track.name,
        subtitle = track.upLine,
        onClick = onClick,
        modifier = modifier,
        active = active,
        trailing = trailing,
    )
}
