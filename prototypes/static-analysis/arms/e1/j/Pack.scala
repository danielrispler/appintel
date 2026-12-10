import io.joern.dataflowengineoss.DefaultSemantics
import io.joern.dataflowengineoss.semanticsloader.{FlowSemantic, Semantics}
import io.joern.dataflowengineoss.semanticsloader.FlowPath.FlowMapping
import io.shiftleft.codepropertygraph.generated.{Cpg, EdgeTypes}
import io.shiftleft.codepropertygraph.generated.nodes.*
import io.shiftleft.semanticcpg.language.*
import scala.collection.mutable
import scala.util.Try
import ujson.Value

object Pack {
  // These are package namespaces from JS type recovery, or platform API types.
  private val receivers = Set("drizzle-orm", "@prisma/client", "stripe", "resend", "nodemailer",
    "@aws-sdk/client-ses", "@aws-sdk/client-sesv2", "@sentry/nextjs", "pino", "winston",
    "__whatwg.console", "@trpc/server", "express", "express-serve-static-core", "hono")

  private def receiver(c: Call) = c.argument.find(_.argumentIndex == 0)

  private def declaredTypes(i: Identifier): Set[String] = i._refOut.collect {
    case p: MethodParameterIn => p.typeFullName
    case l: Local => l.typeFullName
  }.filterNot(_ == "ANY").toSet

  private def primitiveString(c: Call): Boolean = receiver(c).exists {
    case i: Identifier =>
      val declared = declaredTypes(i)
      val types = (declared ++ i.dynamicTypeHintFullName + i.typeFullName) - "ANY"
      types == Set("__ecma.String")
    case l: Literal => l.typeFullName == "__ecma.String"
    case _ => false
  }

  private def receiverApi(c: Call): Option[String] = receiver(c).filterNot(_.code == "this").flatMap { r =>
    val types = r match {
      case i: Identifier => declaredTypes(i) ++ i.dynamicTypeHintFullName + i.typeFullName
      case _ => Set.empty[String]
    }
    val names = (types + c.methodFullName).map(_.takeWhile(_ != ':'))
    names.toList.sorted.find(n => receivers(n) || n.startsWith("drizzle-orm/") || n.startsWith("@aws-sdk/client-"))
  }

  private def api(c: Call, imports: Map[(String,String),List[Import]]): Option[String] = {
    val full = c.methodFullName
    val parts = full.split(":").toList
    parts match {
      case pkg :: tail if Set("bcryptjs","uuid")(pkg) &&
          (tail.lastOption.contains("hash") || tail.lastOption.contains("v5")) =>
        Some(s"$pkg.${tail.last}")
      case "sanitize-html" :: alias :: Nil if imports.getOrElse((c.method.filename,alias),Nil).exists(i =>
          i.code.matches("""(?s)import\s+[\w$]+\s*(?:,.*?)?\s+from\s+['"]sanitize-html['"].*""") ||
          i.importedEntity.contains("sanitize-html:default") || i.code.contains("require(")) =>
        Some("sanitize-html.default")
      case _ if Set("__ecma.String:slice","__ecma.String:substring")(full) && primitiveString(c) =>
        Some(s"String.prototype.${c.name}")
      case _ if Set("SubtleCrypto:encrypt","Crypto:<member>(subtle):encrypt","__whatwg.SubtleCrypto:encrypt",
          "__whatwg.crypto:<member>(subtle):encrypt","__whatwg.crypto:subtle:encrypt",
          "node:crypto:webcrypto:<member>(subtle):encrypt","crypto:webcrypto:<member>(subtle):encrypt")(full) =>
        Some("SubtleCrypto.prototype.encrypt")
      case _ => None
    }
  }

  def install(cpg: Cpg, catalog: Value): Semantics = {
    val imports = cpg.imports.flatMap(i => i.importedAs.map(a => ((i.file.name.headOption.getOrElse(""),a),i)))
      .toList.groupMap(_._1)(_._2)
    val diff = Cpg.newDiffGraphBuilder
    val summaries = mutable.Map.empty[String,FlowSemantic]
    val stubs = mutable.Map.empty[String,NewMethod]
    val hits = mutable.Map.empty[String,Int].withDefaultValue(0)
    cpg.call.filterNot(_.name.startsWith("<operator>.")).foreach { c =>
      val args = c.argument.filter(_.argumentIndex > 0).toList.sortBy(_.argumentIndex)
      val transform = api(c,imports).flatMap(k => catalog.obj.get(k).map(k -> _)).filter { case (_, rule) =>
        val arityOK = rule.obj.get("arity").forall(_.arr.exists(_.num == args.size))
        val boundOK = rule.obj.get("guard").forall(g => g.str == "prefix_bound" && args.size == 2 &&
          args.head.isInstanceOf[Literal] && Try(args.head.code.toDouble).toOption.contains(0.0) &&
          args.last.isInstanceOf[Literal] && Try(args.last.code.toDouble).toOption.exists(_.isFinite))
        arityOK && boundOK
      }
      val isolated = receiverApi(c)
      if ((transform.nonEmpty || isolated.nonEmpty) && !c._callOut.collect { case m: Method => m }.exists(!_.isExternal)) {
        val blocked = transform.map { case (_, r) => r("input").numOpt.map(_.toInt+1).getOrElse(0) }
        val key = transform.map(_._1).orElse(isolated).get
        hits(key) += 1
        // Joern summaries dispatch on Method, while the guards apply to individual calls.
        // Bind only this call site to its external summary, leaving other usages untouched.
        val name = s"<e1-summary>:$key:${args.length}"
        val stub = stubs.getOrElseUpdate(name, NewMethod().name(c.name).fullName(name).isExternal(true))
        c.outE(EdgeTypes.CALL).foreach(diff.removeEdge)
        diff.addEdge(c,stub,EdgeTypes.CALL)
        val indexes = 0 to args.length
        val mappings = (for {
          i <- indexes
          j <- indexes
          if i == j || (j > 0 && !blocked.contains(i))
        } yield FlowMapping(i,j)) ++
          indexes.filterNot(i => blocked.contains(i)).map(i => FlowMapping(i,-1))
        summaries(name) = FlowSemantic(name,mappings.toList)
        // The OSS validator treats the existence of *any* return mapping as tainting
        // the result. Remove the one forbidden input-to-result edge at guarded sites.
        blocked.foreach { i =>
          val inputs = c.argument.filter(_.argumentIndex == i).toSet ++
            (if (i == 0) c.receiver.toSet else Set.empty)
          c.inE(EdgeTypes.REACHING_DEF).filter(e => inputs.exists(_ == e.src)).foreach(diff.removeEdge)
        }
      }
    }
    flatgraph.DiffGraphApplier.applyDiff(cpg.graph,diff)
    System.err.println(ujson.write(ujson.Obj("semantics_sites" -> ujson.Obj.from(hits.toSeq.sortBy(_._1).map {
      case (k,v) => k -> ujson.Num(v)
    }))))
    DefaultSemantics().plus(summaries.values.toList)
  }
}
