package app.musea.player.ui.home

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.*
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Text
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import app.musea.player.core.*
import app.musea.player.ui.*
import app.musea.player.ui.components.*
import app.musea.player.ui.sheets.ActionPill
import app.musea.player.ui.theme.*
import musea.core.CatalogKind
import musea.core.SearchItem

@Composable
internal fun PageHeading(title: String, back: () -> Unit) {
    Row(Modifier.fillMaxWidth().height(58.dp).padding(horizontal=12.dp),verticalAlignment=Alignment.CenterVertically) {
        GlyphBtn(MuseaIcons.Down,Ink.Text,onClick=back)
        Text(title,style=textStyle(21,700,color=Ink.Text))
    }
}

@Composable
internal fun ShelfTitle(title:String, open:(()->Unit)?, next:()->Unit) {
    Row(Modifier.fillMaxWidth().padding(horizontal=20.dp).height(46.dp),verticalAlignment=Alignment.CenterVertically){
        Text(title,Modifier.plainClickable(enabled=open!=null){open?.invoke()},style=textStyle(19,650,color=Ink.Text))
        if(open!=null)GlyphBtn(MuseaIcons.Arrow,Ink.Sub,iconSize=15.dp,width=24.dp,onClick=open)
        Spacer(Modifier.weight(1f))
        Text("换一批",Modifier.plainClickable(onClick=next).padding(vertical=12.dp),style=textStyle(12,500,color=Ink.Sub))
        GlyphBtn(MuseaIcons.Repeat,Ink.Sub,iconSize=15.dp,width=24.dp,onClick=next)
    }
}

@Composable
internal fun Album(row: SearchItem, modifier: Modifier, open: () -> Unit) {
    Column(modifier.plainClickable(onClick=open)) {
        Cover(row.cover, Modifier.fillMaxWidth().aspectRatio(1f), RoundedCornerShape(14.dp))
        Text(row.title,Modifier.padding(top=7.dp),style=textStyle(13,550,color=Ink.Text),maxLines=2,overflow=TextOverflow.Ellipsis)
        Row(Modifier.padding(top=4.dp),verticalAlignment=Alignment.CenterVertically){
            SourceMark(row.provider,14.dp)
            Text(providerName(row.provider),Modifier.padding(start=4.dp),style=textStyle(11,color=Ink.Sub))
        }
    }
}

@Composable
internal fun Person(person: SearchItem) {
    val actions=LocalActions.current
    Column(Modifier.width(72.dp).plainClickable { actions.search(person.title) },horizontalAlignment=Alignment.CenterHorizontally){
        Box(Modifier.size(66.dp)){
            if(person.cover.isBlank()) Avatar(person.title,size=66.dp)
            else Cover(person.cover,Modifier.fillMaxSize(),CircleShape)
            Box(Modifier.align(Alignment.BottomEnd).background(Color.White,CircleShape).padding(2.dp)){SourceMark(person.provider)}
        }
        Text(person.title,Modifier.padding(top=6.dp),textAlign=TextAlign.Center,style=textStyle(12,500,color=Ink.Text),maxLines=1,overflow=TextOverflow.Ellipsis)
    }
}

internal fun LazyListScope.liveShelf(ui: HomeUi, full:Boolean, vm:HomeViewModel, open:(()->Unit)?=null) {
    val rows = if(full)ui.full else ui.live
    item {
        ShelfTitle(if(full)"为你精选" else "音乐现场",open){if(!ui.changing)vm.changeBatch(full)}
        if(ui.notice.isNotEmpty())Text(ui.notice,Modifier.padding(horizontal=20.dp),style=textStyle(12,color=Ink.Sub))
    }
    val count=if(rows.isEmpty() && (ui.changing||ui.loading)) (if(full)12 else 4) else rows.size
    items((count+1)/2){index->
        Row(Modifier.fillMaxWidth().padding(horizontal=20.dp,vertical=6.dp),horizontalArrangement=Arrangement.spacedBy(12.dp)){
            repeat(2){column->
                val row=rows.getOrNull(index*2+column)
                when {
                    row!=null -> LiveCard(row,Modifier.weight(1f))
                    rows.isEmpty() -> Column(Modifier.weight(1f)) {
                        Skeleton(Modifier.fillMaxWidth().aspectRatio(16f/9f))
                        Spacer(Modifier.height(9.dp))
                        Skeleton(Modifier.fillMaxWidth(.72f).height(12.dp))
                        Spacer(Modifier.height(9.dp))
                        Skeleton(Modifier.fillMaxWidth(.45f).height(10.dp))
                    }
                    else -> Spacer(Modifier.weight(1f))
                }
            }
        }
    }
}

@Composable
private fun LiveCard(row: SearchItem, modifier: Modifier) {
    val actions=LocalActions.current
    val engine=LocalEngine.current
    Column(modifier.plainClickable {
        if(row.provider=="bilibili")actions.play(row.toVideo()) else engine.playTracks(listOf(row))
    }) {
        Box(Modifier.fillMaxWidth().aspectRatio(16f/9f)){
            Cover(row.cover,Modifier.fillMaxSize(),RoundedCornerShape(12.dp))
            Text(if(!row.isVideo)"现场音频" else row.duration.ifBlank { "现场视频" },
                Modifier.align(Alignment.TopEnd).padding(6.dp).background(Color(0x82000000),CircleShape).padding(horizontal=6.dp,vertical=2.dp),
                style=textStyle(10,color=Color.White))
        }
        Text(row.title,Modifier.padding(top=7.dp),style=textStyle(13,600,color=Ink.Text),maxLines=1,overflow=TextOverflow.Ellipsis)
        Row(Modifier.padding(top=4.dp),verticalAlignment=Alignment.CenterVertically){
            SourceMark(row.provider,14.dp)
            Text(row.author,Modifier.padding(start=4.dp),style=textStyle(11,color=Ink.Sub),maxLines=1,overflow=TextOverflow.Ellipsis)
        }
    }
}

@Composable
internal fun PlayAll(rows: List<SearchItem>) {
    val engine=LocalEngine.current
    if(rows.isNotEmpty())Row(Modifier.padding(horizontal=20.dp,vertical=12.dp),verticalAlignment=Alignment.CenterVertically) {
        ActionPill("播放全部",true) {engine.playTracks(rows)}
        Text(rows.size.toString()+" 首",style=textStyle(12,color=Ink.Sub))
    }
}

@Composable
internal fun CatalogScreen(title:String, playlist:SearchItem?, music:List<String>, back:()->Unit) {
    var id by remember(music,playlist){mutableStateOf(playlist?.provider ?: music.first())}
    var charts by remember(id){mutableStateOf(emptyList<SearchItem>())}
    var chart by remember(id){mutableStateOf(playlist)}
    var tracks by remember(id,chart?.id){mutableStateOf(emptyList<SearchItem>())}
    var empty by remember(id, chart?.id) { mutableStateOf(false) }
    var failed by remember(id){mutableStateOf(false)}
    var reload by remember {mutableIntStateOf(0)}
    val scope = MuseaCore.cacheScope(MuseaCore.scopes.collectAsState().value[id].orEmpty(),
        MuseaCore.playableOnly.collectAsState().value)
    val list=rememberLazyListState()
    LaunchedEffect(id,reload,scope) {
        if(playlist!=null)return@LaunchedEffect
        failed=false
        charts=HomeCache.read(id,"charts",scope)
        fun initial()=charts.firstOrNull { it.title.contains("热歌") } ?: charts.firstOrNull()
        chart=initial()
        val incoming=optional { MuseaCore.catalog { it.catalog(id,CatalogKind.CHARTS,"") } }
        if(!incoming.isNullOrEmpty()){
            charts=incoming
            chart=incoming.find { it.id==chart?.id } ?: initial()
            HomeCache.save(id,"charts",scope,charts)
        } else if(chart==null)failed=true
    }
    LaunchedEffect(id,chart?.id,reload,scope) {
        val target=chart ?: return@LaunchedEffect
        empty=false
        failed=false
        list.scrollToItem(0)
        val kind=if(playlist==null)CatalogKind.CHART else CatalogKind.PLAYLIST
        val cacheKey=if(playlist==null)"chart" else "playlist"
        val tag=scope.takeIf { it.isNotEmpty() }?.let { it+":"+target.id }.orEmpty()
        tracks=HomeCache.read(id,cacheKey,tag)
        val incoming=optional {MuseaCore.catalog {it.catalog(id,kind,target.id)}}
        if(incoming != null){
            empty=incoming.isEmpty()
            tracks=incoming
            HomeCache.save(id,cacheKey,tag,incoming)
        }else failed=true
    }
    Column {
        PageHeading(title,back)
        if(playlist==null) SourceTabs(music,id,""){id=it}
        LazyColumn(Modifier.fillMaxSize(),state=list,contentPadding=PaddingValues(bottom=16.dp)){
            if(charts.isNotEmpty())item {
                LazyRow(contentPadding=PaddingValues(horizontal=20.dp),horizontalArrangement=Arrangement.spacedBy(8.dp)){
                    items(charts){row->ActionPill(row.title,chart?.id==row.id){chart=row}}
                }
            }
            chart?.let { row ->
                item {
                    Row(Modifier.fillMaxWidth().padding(20.dp).background(LocalPalette.current.tint,RoundedCornerShape(18.dp)).padding(14.dp),
                        verticalAlignment=Alignment.CenterVertically){
                        Cover(row.cover,Modifier.size(92.dp),RoundedCornerShape(14.dp))
                        Column(Modifier.padding(start=14.dp)){
                            Text(row.title,style=textStyle(19,650,color=Ink.Text),maxLines=2,overflow=TextOverflow.Ellipsis)
                            Text(providerName(id),style=textStyle(12,color=Ink.Sub))
                        }
                    }
                }
            }
            if(failed)item {Text("暂时无法刷新，点击重试",Modifier.padding(20.dp).plainClickable {reload++},style=textStyle(13,color=Ink.Sub))}
            if(empty)item { Text("当前账号暂无可展示歌曲", Modifier.padding(20.dp), style=textStyle(13,color=Ink.Sub)) }
            else if(tracks.isEmpty()&&!failed)item {LoadingRows(8)}
            else {
                item {PlayAll(tracks)}
                itemsIndexed(tracks){i,row-> CatalogRow(row,row.rank.toInt().takeIf { it > 0 } ?: (i+1))}
            }
        }
    }
}
